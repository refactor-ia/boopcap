//! El micrófono y la conversión entre los formatos de audio del sistema y los del mezclador.

use objc2::{rc::autoreleasepool, runtime::Bool};
use objc2_avf_audio::*;
use objc2_core_audio_types::*;
use objc2_core_media::*;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};

use super::*;

/// Mientras exista, graba un micrófono.
pub struct Microphone {
    session: Retained<AVCaptureSession>,
    observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    /// La sesión no lo retiene.
    _delegate: Retained<Delegate>,
}

pub struct DelegateIvars {
    writer: Arc<Mutex<Writer>>,
    on_interrupted: Arc<OnInterrupted>,
    /// El micrófono puede usar otro reloj que la pantalla.
    session: Retained<AVCaptureSession>,
}

define_class!(
    // SAFETY: NSObject no pide nada especial a sus subclases y `Delegate` no implementa `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "BoopcapMicrophoneOutput"]
    #[ivars = DelegateIvars]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureAudioDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn output(
            &self,
            _output: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            let ivars = self.ivars();
            // SAFETY: el audio es válido durante la llamada.
            let time = unsafe {
                let time = sample.presentation_time_stamp();
                match ivars.session.synchronizationClock() {
                    Some(clock) => CMSyncConvertTime(time, &clock, &CMClock::host_time_clock()),
                    None => time,
                }
            };
            let added = ivars.writer.lock().unwrap().add_audio(0, sample, time);
            if let Err(reason) = added {
                (ivars.on_interrupted)(reason);
            }
        }
    }
);

impl Microphone {
    /// Sin uno elegido, usa el del sistema.
    pub fn start(
        chosen: Option<Retained<AVCaptureDevice>>,
        writer: &Arc<Mutex<Writer>>,
        on_interrupted: &Arc<OnInterrupted>,
    ) -> Result<Self, String> {
        let failed = |e| format!("No se pudo usar el micrófono: {}", describe(e));
        // SAFETY: las llamadas siguen la documentación de AVFoundation.
        unsafe {
            let device = chosen
                .or_else(|| AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeAudio.unwrap()))
                .ok_or("No se encontró ningún micrófono.")?;
            let input =
                AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(failed)?;
            let output = AVCaptureAudioDataOutput::new();
            output.setAudioSettings(Some(&pcm_settings()));
            let session = AVCaptureSession::new();
            if !session.canAddInput(&input) || !session.canAddOutput(&output) {
                return Err("No se pudo usar el micrófono. Puede que esté ocupado.".into());
            }
            session.addInput(&input);
            session.addOutput(&output);

            let delegate = Delegate::alloc().set_ivars(DelegateIvars {
                writer: writer.clone(),
                on_interrupted: on_interrupted.clone(),
                session: session.clone(),
            });
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            let queue = DispatchQueue::new("com.refactoria.boopcap.microphone", None);
            output.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*delegate)),
                Some(&queue),
            );
            // Sin micrófono el video seguiría mudo sin que nadie se entere.
            let observers = vec![
                observe(
                    AVCaptureDeviceWasDisconnectedNotification,
                    &device,
                    on_interrupted,
                    "se desconectó el micrófono",
                ),
                observe(
                    AVCaptureSessionRuntimeErrorNotification,
                    &session,
                    on_interrupted,
                    "falló el micrófono",
                ),
            ];
            let microphone = Self {
                session,
                observers,
                _delegate: delegate,
            };
            microphone.session.startRunning();
            if !microphone.session.isRunning() {
                return Err("No se pudo encender el micrófono.".into());
            }
            Ok(microphone)
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        // SAFETY: son los avisos que registró `start`.
        unsafe {
            for observer in &self.observers {
                NSNotificationCenter::defaultCenter().removeObserver((**observer).as_ref());
            }
            self.session.stopRunning();
        }
    }
}

unsafe fn observe(
    name: &NSNotificationName,
    object: &AnyObject,
    on_interrupted: &Arc<OnInterrupted>,
    reason: &'static str,
) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let on_interrupted = on_interrupted.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| on_interrupted(reason.into()));
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            Some(object),
            None,
            &block,
        )
    }
}

/// Los micrófonos conectados.
pub fn microphones() -> Result<Vec<Device>, String> {
    // SAFETY: las constantes existen desde macOS 14, que es lo que pide la app.
    unsafe {
        let kinds = [AVCaptureDeviceTypeMicrophone, AVCaptureDeviceTypeExternal];
        Ok(devices(&kinds, AVMediaTypeAudio))
    }
}

/// Los dispositivos conectados de esos tipos. No enciende nada ni pide permisos.
pub fn devices(kinds: &[&AVCaptureDeviceType], media: Option<&AVMediaType>) -> Vec<Device> {
    // La ventana los pide todo el tiempo desde hilos que nunca vacían la memoria temporal.
    autoreleasepool(|_| {
        // SAFETY: solo consulta los dispositivos.
        unsafe {
            let found =
                AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
                    &NSArray::from_slice(kinds),
                    media,
                    AVCaptureDevicePosition::Unspecified,
                );
            found
                .devices()
                .iter()
                .map(|device| Device {
                    id: device.uniqueID().to_string(),
                    name: device.localizedName().to_string(),
                })
                .collect()
        }
    })
}

/// `None` si no está conectado.
pub fn find_microphone(id: &str) -> Option<Retained<AVCaptureDevice>> {
    // SAFETY: solo consulta los dispositivos.
    unsafe {
        AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id))
            .filter(|device| device.isConnected())
    }
}

/// Pide el permiso si todavía no se respondió. Sin permiso, macOS entrega silencio y no un error.
pub fn ensure_microphone() -> Result<(), String> {
    // SAFETY: la constante existe desde macOS 10.7 y el bloque vive hasta que el sistema lo llama.
    let allowed = unsafe {
        let audio = AVMediaTypeAudio.unwrap();
        match AVCaptureDevice::authorizationStatusForMediaType(audio) {
            AVAuthorizationStatus::Authorized => true,
            AVAuthorizationStatus::NotDetermined => {
                let (sender, answer) = mpsc::channel();
                let done = RcBlock::new(move |granted: Bool| {
                    let _ = sender.send(granted.as_bool());
                });
                AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &done);
                // La respuesta depende de la persona: no tiene límite de tiempo.
                answer.recv().unwrap_or(false)
            }
            _ => false,
        }
    };
    allowed.then_some(()).ok_or_else(|| {
        "Boopcap no tiene permiso para usar el micrófono. Activalo en Ajustes del Sistema > \
         Privacidad y seguridad > Micrófono, o grabá sin micrófono."
            .into()
    })
}

fn settings(
    entries: &[(Option<&'static NSString>, u32)],
) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<_>, Vec<Retained<AnyObject>>) = entries
        .iter()
        .map(|(key, value)| (key.unwrap(), NSNumber::new_u32(*value).into()))
        .unzip();
    NSDictionary::from_retained_objects(&keys, &values)
}

pub fn aac_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: las constantes existen en todas las versiones que admite la app.
    unsafe {
        settings(&[
            (AVFormatIDKey, kAudioFormatMPEG4AAC),
            (AVSampleRateKey, SAMPLE_RATE),
            (AVNumberOfChannelsKey, CHANNELS as u32),
            (AVEncoderBitRateKey, AUDIO_BITRATE),
        ])
    }
}

fn pcm_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: ídem.
    unsafe {
        settings(&[
            (AVFormatIDKey, kAudioFormatLinearPCM),
            (AVSampleRateKey, SAMPLE_RATE),
            (AVNumberOfChannelsKey, CHANNELS as u32),
            (AVLinearPCMBitDepthKey, 32),
            (AVLinearPCMIsFloatKey, 1),
            (AVLinearPCMIsNonInterleaved, 0),
            (AVLinearPCMIsBigEndianKey, 0),
        ])
    }
}

/// Copia el audio como estéreo intercalado. El sistema puede mandar los canales por separado.
pub unsafe fn stereo(sample: &CMSampleBuffer) -> Result<Vec<f32>, String> {
    const UNEXPECTED: &str = "el sistema mandó el audio en un formato inesperado";
    unsafe {
        let format = sample.format_description().ok_or(UNEXPECTED)?;
        let format = CMAudioFormatDescriptionGetStreamBasicDescription(&format)
            .as_ref()
            .ok_or(UNEXPECTED)?;
        if format.mSampleRate != f64::from(SAMPLE_RATE)
            || format.mBitsPerChannel != 32
            || format.mFormatFlags & kAudioFormatFlagIsFloat == 0
        {
            return Err(UNEXPECTED.into());
        }
        let mut size = 0;
        sample.audio_buffer_list_with_retained_block_buffer(
            &mut size,
            std::ptr::null_mut(),
            0,
            None,
            None,
            0,
            std::ptr::null_mut(),
        );
        // `u64` para respetar la alineación de los punteros que lleva adentro.
        let mut memory = vec![0u64; size.div_ceil(8)];
        let list = memory.as_mut_ptr().cast::<AudioBufferList>();
        let mut block = std::ptr::null_mut();
        let status = sample.audio_buffer_list_with_retained_block_buffer(
            std::ptr::null_mut(),
            list,
            size,
            None,
            None,
            0,
            &mut block,
        );
        // Mantiene vivos los datos mientras se copian.
        let _block = NonNull::new(block).map(|block| CFRetained::from_raw(block));
        if status != 0 {
            return Err(format!("no se pudo leer el audio ({status})"));
        }
        let buffers = std::slice::from_raw_parts(
            (&raw const (*list).mBuffers).cast::<AudioBuffer>(),
            (*list).mNumberBuffers as usize,
        );
        let channels: Vec<(&[f32], usize)> = buffers
            .iter()
            .filter(|buffer| !buffer.mData.is_null())
            .flat_map(|buffer| {
                let count = buffer.mNumberChannels as usize;
                let data = std::slice::from_raw_parts(
                    buffer.mData.cast::<f32>(),
                    buffer.mDataByteSize as usize / size_of::<f32>(),
                );
                (0..count).map(move |channel| (&data[channel.min(data.len())..], count))
            })
            .collect();
        let left = channels.first().ok_or(UNEXPECTED)?;
        let right = channels.get(1).unwrap_or(left);
        let of = |(data, step): (&[f32], usize)| data.iter().step_by(step).copied().collect();
        let (left, right): (Vec<f32>, Vec<f32>) = (of(*left), of(*right));
        Ok(left
            .into_iter()
            .zip(right)
            .flat_map(|(l, r)| [l, r])
            .collect())
    }
}

/// Arma el audio que recibe el codificador.
pub unsafe fn sample(samples: &[f32], time: CMTime) -> Result<CFRetained<CMSampleBuffer>, String> {
    let bytes = size_of_val(samples);
    let frame = (CHANNELS * size_of::<f32>()) as u32;
    let format = AudioStreamBasicDescription {
        mSampleRate: f64::from(SAMPLE_RATE),
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: frame,
        mFramesPerPacket: 1,
        mBytesPerFrame: frame,
        mChannelsPerFrame: CHANNELS as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let check = |status| match status {
        0 => Ok(()),
        _ => Err(format!("no se pudo preparar el audio ({status})")),
    };
    unsafe {
        let mut block = std::ptr::null_mut();
        check(CMBlockBuffer::create_with_memory_block(
            None,
            std::ptr::null_mut(),
            bytes,
            None,
            std::ptr::null(),
            0,
            bytes,
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        ))?;
        let block = CFRetained::from_raw(NonNull::new(block).ok_or("falta memoria")?);
        check(CMBlockBuffer::replace_data_bytes(
            NonNull::from(samples).cast(),
            &block,
            0,
            bytes,
        ))?;
        let mut description = std::ptr::null();
        check(CMAudioFormatDescriptionCreate(
            None,
            NonNull::from(&format),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            None,
            NonNull::from(&mut description),
        ))?;
        let description =
            CFRetained::from_raw(NonNull::new(description.cast_mut()).ok_or("falta memoria")?);
        let mut sample = std::ptr::null_mut();
        check(CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            None,
            &block,
            &description,
            (samples.len() / CHANNELS) as isize,
            time,
            std::ptr::null(),
            NonNull::from(&mut sample),
        ))?;
        Ok(CFRetained::from_raw(
            NonNull::new(sample).ok_or("falta memoria")?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_audio_vuelve_igual_despues_de_convertirlo() {
        let samples = [0.1, -0.2, 0.3, -0.4];
        let time = unsafe { CMTime::new(5, SAMPLE_RATE as i32) };
        let sample = unsafe { sample(&samples, time) }.unwrap();
        assert_eq!(unsafe { stereo(&sample) }.unwrap(), samples);
        assert_eq!(
            unsafe { sample.presentation_time_stamp().seconds() },
            unsafe { time.seconds() }
        );
    }
}
