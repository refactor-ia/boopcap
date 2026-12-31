#!/bin/bash
# Material sintético. Nada sale de la pantalla, la cámara ni el micrófono de nadie.
set -euo pipefail
out=${1:?carpeta de salida}; chrome=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$out"
if [ ! -s "$out/doc.png" ]; then
  "$chrome" --headless=new --user-data-dir="$out/chrome-doc" --force-color-profile=srgb --hide-scrollbars \
    --window-size=3840,9360 --screenshot="$out/doc.png" "file://$here/media.html" 2>/dev/null &
  pid=$!; for _ in $(seq 60); do [ -s "$out/doc.png" ] && break; sleep 1; done; sleep 2; kill $pid 2>/dev/null || true
fi
ff="ffmpeg -hide_banner -loglevel error -y"
tag="-pix_fmt yuv420p -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709 -movflags +faststart"
to709="scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+bicubic,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709"
# Fila de arriba: los 16 bits del número de cuadro. Fila de abajo: los mismos, invertidos.
bits="color=black:s=16x2:r=30,format=gray,geq=lum='255*abs(mod(floor(N/pow(2\,X))\,2)-Y)',format=gbrp"
beep="aevalsrc='0.5*sin(2*PI*1000*t)*lt(mod(t\,5)\,0.1)|0.5*sin(2*PI*1000*t)*lt(mod(t\,5)\,0.1)':s=48000"
colors=(ffffff 000000 808080 c82828 28a03c 2846c8 e6b428 d6a082)

screen() { # nombre ancho alto segundos crf
  local w=$2 h=$3 boxes="" i
  for i in 0 1 2 3 4 5 6 7; do
    boxes+=",drawbox=x=$((w*(34+4*i)/100)):y=$((h*52/100)):w=$((w*4/100+1)):h=$((h*8/100)):c=0x${colors[i]}:t=fill"
  done
  $ff -loop 1 -framerate 30 -i "$out/doc.png" -filter_complex "
    [0]format=gbrp,crop=3840:2160:0:'mod(n*4\,7200)',scale=$w:$h:flags=area
      ,drawbox=x=iw*0.32:y=ih*0.42:w=iw*0.36:h=ih*0.28:c=0x202020:t=fill$boxes[a];
    $bits,scale=$((w*32/100)):$((h*6/100)):flags=neighbor[b];
    color=white:s=$((w*32/100))x$((h*6/100)):r=30,format=gbrp[f];
    [a][b]overlay=x=$((w*34/100)):y=$((h*44/100)):format=gbrp[c];
    [c][f]overlay=x=$((w*34/100)):y=$((h*62/100)):format=gbrp:enable='lt(mod(n\,150)\,3)',$to709[v]" \
    -f lavfi -i "$beep" -map "[v]" -map 1:a -t "$4" \
    -c:v libx264 -preset veryfast -crf "$5" -g 60 -c:a aac -b:a 160k $tag "$out/$1.mp4"
}
camera() { # nombre ancho alto segundos
  local w=$2 h=$3 boxes="" i
  for i in 0 1 2 3 4 5 6 7; do
    boxes+=",drawbox=x=$((w*(35*10+375*i/10)/1000)):y=$((h*52/100)):w=$((w*4/100)):h=$((h*8/100)):c=0x${colors[i]}:t=fill"
  done
  $ff -f lavfi -i "testsrc2=s=$2x$3:r=30" -filter_complex "[0]format=gbrp$boxes[a];
    $bits,scale=$((w*30/100/16*16)):$((h*8/100)):flags=neighbor[b];
    [a][b]overlay=x=$((w*35/100)):y=$((h*40/100)):format=gbrp,$to709[v]" -map "[v]" -t "$4" \
    -c:v libx264 -preset veryfast -crf 16 -g 60 $tag "$out/$1.mp4"
}
[ -s "$out/screen-4k.mp4" ] || screen screen-4k 3840 2160 60 16
[ -s "$out/screen-1080.mp4" ] || screen screen-1080 1920 1080 60 16
[ -s "$out/camera.mp4" ] || camera camera 1280 720 60
[ -s "$out/screen-long.mp4" ] || screen screen-long 960 540 1800 20
[ -s "$out/camera-long.mp4" ] || camera camera-long 640 360 1800
# Solo para memoria: 5 minutos en 4K, el mismo minuto repetido sin recodificar.
[ -s "$out/screen-4k5.mp4" ] || $ff -stream_loop 4 -i "$out/screen-4k.mp4" -f lavfi -i "$beep" -map 0:v -map 1:a -t 300 -c:v copy -c:a aac "$out/screen-4k5.mp4"
[ -s "$out/camera5.mp4" ] || $ff -stream_loop 4 -i "$out/camera.mp4" -c copy "$out/camera5.mp4"
ls -la "$out"/*.mp4
