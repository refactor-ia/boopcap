//! Busca los clics mientras se graba y después arma el video que se acerca a ellos.

use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc},
    time::Duration,
};

use block2::RcBlock;
use objc2::{ClassType, rc::Retained, runtime::ProtocolObject};
use objc2_av_foundation::*;
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGAffineTransform, CGPoint,
    CGRect,
};
use objc2_core_graphics::{
    CGEvent, CGEventSource, CGEventSourceStateID, CGMouseButton, CGRectContainsPoint,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGWindowBounds, kCGWindowName, kCGWindowOwnerPID,
};
use objc2_core_media::{CMTime, CMTimeRange};
use objc2_foundation::{NSArray, NSError, NSURL};

use super::{Writer, describe, error_text, moment, now};
use crate::{
    camera,
    record::{
        Clicks, FRAME_RATE,
        mixer::SAMPLE_RATE,
        zoom::{Area, Click, View, ramps},
    },
};

/// Cada cuánto se mira el botón: un clic dura bastante más.
const POLL: Duration = Duration::from_millis(8);

/// Anota los clics hasta que se cierra el video.
pub fn watch(writer: Weak<Mutex<Writer>>, area: Area) -> Clicks {
    let clicks = Clicks::default();
    let found = clicks.clone();
    std::thread::spawn(move || {
        let mut was_pressed = pressed();
        while let Some(writer) = writer.upgrade() {
            let is_pressed = pressed();
            if is_pressed && !was_pressed {
                add_click(&writer, &area, &found);
            }
            was_pressed = is_pressed;
            if writer.lock().unwrap().finished {
                return;
            }
            drop(writer);
            std::thread::sleep(POLL);
        }
    });
    clicks
}

fn pressed() -> bool {
    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

fn add_click(writer: &Arc<Mutex<Writer>>, area: &Area, clicks: &Clicks) {
    let time = now();
    let at = CGEvent::location(CGEvent::new(None).as_deref());
    let Some((x, y)) = area.locate(at.x, at.y) else {
        return;
    };
    if on_hidden_window(at) {
        return;
    }
    let writer = writer.lock().unwrap();
    // Como con el sonido, lo que cae en una pausa no tiene ningún tramo.
    let piece = writer.timeline.pieces(time, 1).pop();
    if let (Some(start), Some((time, _))) = (writer.start, piece)
        && time >= start
    {
        let time = (time - start) as f64 / f64::from(SAMPLE_RATE);
        clicks.lock().unwrap().push(Click { time, x, y });
    }
}

/// Las ventanas de Boopcap no salen en el video, salvo la cámara. Sin esto, detener la grabación
/// desde la barra contaría siempre como un clic.
fn on_hidden_window(at: CGPoint) -> bool {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(windows) = CGWindowListCopyWindowInfo(options, 0) else {
        return false;
    };
    // SAFETY: así documenta el sistema el contenido de la lista. Las constantes existen siempre.
    unsafe {
        let windows: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
            CFRetained::cast_unchecked(windows);
        // Van de adelante hacia atrás: la primera que está ahí es la que recibe el clic.
        windows
            .iter()
            .find(|window| {
                let bounds = window.get(kCGWindowBounds);
                let bounds = bounds.and_then(|b| b.downcast::<CFDictionary>().ok());
                let mut rect = CGRect::ZERO;
                CGRectMakeWithDictionaryRepresentation(bounds.as_deref(), &mut rect)
                    && CGRectContainsPoint(rect, at)
            })
            .is_some_and(|window| {
                let owner = window.get(kCGWindowOwnerPID);
                let owner = owner.and_then(|o| o.downcast::<CFNumber>().ok()?.as_i64());
                let title = window.get(kCGWindowName);
                let title = title.and_then(|t| t.downcast::<CFString>().ok());
                owner == Some(i64::from(std::process::id()))
                    && title.is_none_or(|title| title.to_string() != camera::TITLE)
            })
    }
}

/// Espera a que termine. `output` no tiene que existir; `original` solo se lee.
pub fn compose(original: &Path, clicks: &[Click], output: &Path) -> Result<(), String> {
    let url = |path| NSURL::from_file_path(path).ok_or("la ruta del video no es válida");
    let (original, output) = (url(original)?, url(output)?);
    // SAFETY: las llamadas siguen la documentación de AVFoundation y todo se usa desde este hilo.
    // Las constantes existen desde macOS 11 y la app pide macOS 14.
    unsafe {
        let asset = AVURLAsset::assetWithURL(&original);
        let track = video_track(&asset)?;
        let size = track.naturalSize();
        let duration = asset.duration();

        let layer =
            AVMutableVideoCompositionLayerInstruction::videoCompositionLayerInstructionWithAssetTrack(
                &track,
            );
        for ramp in ramps(clicks, (size.width, size.height), duration.seconds()) {
            let start = in_ticks(ramp.start);
            layer.setTransformRampFromStartTransform_toEndTransform_timeRange(
                transform(ramp.from),
                transform(ramp.to),
                CMTimeRange {
                    start: moment(start),
                    duration: moment(in_ticks(ramp.end) - start),
                },
            );
        }
        let instruction = AVMutableVideoCompositionInstruction::videoCompositionInstruction();
        instruction.setTimeRange(CMTimeRange {
            start: moment(0),
            duration,
        });
        instruction.setLayerInstructions(&NSArray::from_slice(&[layer.as_super()]));

        let composition = AVMutableVideoComposition::videoComposition();
        composition.setRenderSize(size);
        composition.setFrameDuration(CMTime::new(1, FRAME_RATE as i32));
        composition.setColorPrimaries(AVVideoColorPrimaries_ITU_R_709_2);
        composition.setColorTransferFunction(AVVideoTransferFunction_ITU_R_709_2);
        composition.setColorYCbCrMatrix(AVVideoYCbCrMatrix_ITU_R_709_2);
        composition.setInstructions(&NSArray::from_slice(&[ProtocolObject::from_ref(
            &*instruction,
        )]));

        let export = AVAssetExportSession::exportSessionWithAsset_presetName(
            &asset,
            AVAssetExportPresetHighestQuality,
        )
        .ok_or("macOS no puede convertir este video")?;
        export.setOutputURL(Some(&output));
        export.setOutputFileType(AVFileTypeMPEG4);
        export.setVideoComposition(Some(&composition));
        let (done, finished) = mpsc::channel();
        export.exportAsynchronouslyWithCompletionHandler(&RcBlock::new(move || {
            let _ = done.send(());
        }));
        // Sin límite de tiempo: depende de lo que dure la grabación.
        let _ = finished.recv();
        if export.status() == AVAssetExportSessionStatus::Completed {
            Ok(())
        } else {
            Err(export
                .error()
                .map_or_else(|| "error desconocido".into(), describe))
        }
    }
}

unsafe fn video_track(asset: &AVAsset) -> Result<Retained<AVAssetTrack>, String> {
    struct Track(Retained<AVAssetTrack>);
    // SAFETY: no cambia después de creada.
    unsafe impl Send for Track {}

    let (sender, track) = mpsc::channel();
    let done = RcBlock::new(
        move |tracks: *mut NSArray<AVAssetTrack>, error: *mut NSError| {
            // SAFETY: el sistema pasa punteros válidos o nulos.
            let result = match unsafe { tracks.as_ref() } {
                Some(tracks) => tracks
                    .firstObject()
                    .map(Track)
                    .ok_or_else(|| "la grabación no tiene imagen".into()),
                None => Err(unsafe { error_text(error) }),
            };
            let _ = sender.send(result);
        },
    );
    unsafe {
        asset.loadTracksWithMediaType_completionHandler(AVMediaTypeVideo.unwrap(), &done);
    }
    track
        .recv_timeout(super::TIMEOUT)
        .map_err(|_| "el sistema tardó demasiado en abrir la grabación")?
        .map(|track| track.0)
}

fn transform(view: View) -> CGAffineTransform {
    CGAffineTransform {
        a: view.scale,
        b: 0.0,
        c: 0.0,
        d: view.scale,
        tx: view.x,
        ty: view.y,
    }
}

fn in_ticks(seconds: f64) -> i64 {
    (seconds * f64::from(SAMPLE_RATE)).round() as i64
}
