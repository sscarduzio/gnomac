#!/bin/bash
# Inside a machine: is there a font for every script macOS draws, and do the fonts of last resort stay off the rest?
# One character per script (guest/99-gnomac-fonts.conf has the ranges). Prints what is wrong, exits 1.
bad=
# the font that draws a character; nothing when even the best match lacks it
font() {
  local f
  f=$(fc-match "sans-serif:charset=$1" -f '%{family[0]}')
  [ -z "$(fc-list ":family=$f:charset=$1" family)" ] || echo "$f"
}
# Hangul Kana Han Arabic Hebrew Devanagari Bengali Gurmukhi Gujarati Odia Tamil Telugu Kannada Malayalam Sinhala Thai
# Lao Tibetan Burmese Georgian Amharic Cherokee Khmer Mongolian Syriac Thaana N'Ko Armenian Balinese Javanese Cham
# Tifinagh Vai Yi Adlam Lisu Runes Cuneiform Hieroglyphs, a chess piece
for c in c548 3042 4e00 627 5d0 905 985 a05 a85 b05 b85 c05 c85 d05 d85 e01 e81 f40 1000 10d0 1200 13a0 1780 1820 710 \
  780 7ca 531 1b05 a984 aa00 2d30 a500 a000 1e900 a4d0 16a0 12000 13000 265e; do
  f=$(font $c)
  case $f in "") bad+=" U+$c: no font;" ;; HanaMin* | Unifont*) bad+=" U+$c: drawn by $f;" ;; esac
done
# digits stay with their script's font: old scripts' fonts have them too
for c in 96b:Devanagari 9e8:Bengali a6a:Gurmukhi be8:Tamil; do
  f=$(font "${c%:*}")
  [[ $f = *"${c#*:}"* ]] || bad+=" U+${c%:*}: drawn by $f, not a ${c#*:} font;"
done
# rare Chinese characters, which only the last two have (the second is newer than HanaMin)
for c in 2a700 9ff0; do [ -n "$(font $c)" ] || bad+=" U+$c: no font;"; done
f=$(fc-match sans-serif family)
[ "$f" = "Noto Sans" ] || bad+=" plain text is in $f;"
echo "${bad:-every script has a font}"
[ -z "$bad" ]
