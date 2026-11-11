#!/usr/bin/env bash
# Composites the social preview, README banner and terminal demo GIF from
# mascot.png. Run on the render machine (needs ffmpeg, DejaVu and Fira Code fonts):
#   design/cards.sh <render-dir> <memory-lane-binary>
set -euo pipefail

out=$1
bin=$2
# Each run gets its own scratch folder of intermediate frames; nothing is deleted.
work="$out/_work/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$work"

bold=/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf
sans=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
mono=/usr/share/fonts/truetype/firacode/FiraCode-Regular.ttf
gold=0xF5B83D
red=0xC0161A
bg=0x141418

printf 'memory-lane' > "$work/title"
printf 'Big Dale checks your idle RAM, CPU and GPU' > "$work/line1"
printf 'and writes somebody one email a day about it.' > "$work/line2"
printf 'macOS  |  Linux  |  Windows  |  Rust  |  PG-13' > "$work/chips"
printf '"I'"'"'m not hoarding. I'"'"'m saving."  - Big Dale' > "$work/quote"

# Diagonal gold stripe behind the mascot, on a charcoal field.
stripe() { # width height stripe_start stripe_end
    echo "geq=r='if(between(X+Y*0.5,$3,$4),245,if(between(X+Y*0.5,$4,$4+14),192,20))':g='if(between(X+Y*0.5,$3,$4),184,if(between(X+Y*0.5,$4,$4+14),22,20))':b='if(between(X+Y*0.5,$3,$4),61,if(between(X+Y*0.5,$4,$4+14),26,24))'"
}

text() { # file font size color x y
    echo "drawtext=expansion=none:textfile=$work/$1:fontfile=$2:fontsize=$3:fontcolor=$4:x=$5:y=$6"
}

ffmpeg -loglevel error -y \
    -f lavfi -i "color=c=$bg:s=1280x640,format=rgb24" -i "$out/mascot.png" \
    -filter_complex "[0]$(stripe 1280 640 260 400)[bg];[1]scale=-1:640[m];[bg][m]overlay=10:0,\
$(text title $bold 96 $gold 480 150),$(text line1 $sans 30 white 484 290),$(text line2 $sans 30 white 484 332),\
drawbox=x=480:y=410:w=740:h=56:color=$red:t=fill,$(text chips $bold 26 white 502 424),\
$(text quote $sans 24 0x9A9AA0 484 540)" \
    -frames:v 1 "$out/social-preview.png"

ffmpeg -loglevel error -y \
    -f lavfi -i "color=c=$bg:s=1500x400,format=rgb24" -i "$out/mascot.png" \
    -filter_complex "[0]$(stripe 1500 400 120 240)[bg];[1]scale=-1:400[m];[bg][m]overlay=-10:0,\
$(text title $bold 104 $gold 400 70),$(text line1 $sans 32 white 404 210),$(text line2 $sans 32 white 404 252),\
drawbox=x=400:y=318:w=700:h=52:color=$red:t=fill,$(text chips $bold 24 white 420 330)" \
    -frames:v 1 "$out/banner.png"

ffmpeg -loglevel error -y -i "$out/mascot.png" -vf scale=512:512 "$out/logo-512.png"

# Terminal demo: type the command, then reveal the email a few lines at a time.
cmd='memory-lane preview --force --day 61'
MEMORY_LANE_SEED=61 MEMORY_LANE_TODAY=2026-11-10 MEMORY_LANE_STATE_DIR="$work/state" \
    "$bin" preview --force --day 61 \
    | grep -vE '^(From|To|Date|MIME-Version|Content-Type|Content-Transfer-Encoding|Auto-Submitted):' \
    | fold -s -w 76 > "$work/output"
total=$(wc -l < "$work/output")
height=$(( total * 24 + 110 ))
# drawtext clips tall multi-line boxes, so each line gets its own file and filter.
for (( i = 1; i <= total; i++ )); do
    sed -n "${i}p" "$work/output" | tr -d '\n' > "$work/line$i"
done
frame=0
render() { # prompt-text-file lines-to-show
    local i filters="drawbox=x=0:y=0:w=880:h=34:color=0x24242A:t=fill,\
drawbox=x=16:y=11:w=12:h=12:color=$red:t=fill,drawbox=x=36:y=11:w=12:h=12:color=$gold:t=fill,\
drawbox=x=56:y=11:w=12:h=12:color=0x3FA34D:t=fill,\
drawtext=expansion=none:textfile=$1:fontfile=$mono:fontsize=17:fontcolor=$gold:x=20:y=50"
    for (( i = 1; i <= $2 && i <= total; i++ )); do
        [[ -s "$work/line$i" ]] || continue
        filters+=",drawtext=expansion=none:textfile=$work/line$i:fontfile=$mono:fontsize=17:fontcolor=0xE8E6E3:x=20:y=$(( 58 + i * 24 ))"
    done
    ffmpeg -loglevel error -y -f lavfi -i "color=c=$bg:s=880x$height" -vf "$filters" \
        -frames:v 1 "$work/f$(printf %04d $frame).png"
    frame=$((frame + 1))
}
for (( i = 2; i <= ${#cmd} + 2; i += 3 )); do
    printf '$ %s' "${cmd:0:i}" > "$work/prompt"
    render "$work/prompt" 0
done
printf '$ %s' "$cmd" > "$work/prompt"
for (( n = 3; n < total + 3; n += 3 )); do
    render "$work/prompt" "$n"
done
for _ in $(seq 25); do render "$work/prompt" "$total"; done

ffmpeg -loglevel error -y -framerate 8 -i "$work/f%04d.png" \
    -vf "split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse=dither=none" \
    -loop 0 "$out/demo.gif"
