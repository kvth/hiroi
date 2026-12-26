# Pages for OCR tests

`PaddleOcrModelsTest` reads these with PaddleOCR's models and counts how many of the Japanese characters `truth.json` lists for each it finds; `truth.json` also lists the saved screens in `../captures/` it reads, among them the test manga page (`../mokuro/`), whose bubbles must each be one box. The pages are the HTML files next to them, as Android 15's WebView shell showed them on the emulator, cut to the page:

- `p1`: paragraphs in small and larger text with rarer kanji (犇, 檸檬, 囁, 憂鬱, 齟齬, 躊躇)
- `p2`: vertical text in a serif font, with furigana (`<ruby>`)
- `p3`: kanji standing alone on cards, and 薔薇
- `p4`: subtitles with an outline on gradients and stripes, coloured text on colour
- `p5`: vertical text in speech bubbles on a busy background
- `p6`: vertical text with ー, small kana, 、。 and ……
- `p7`: 犇 alone and big as a reel's title, with a play button over the line under it
- `p8`: short words standing alone, as on signs and in a post's stickers: rows on colour, outlined on a gradient, in a pill, two short columns
- `p9`: vertical text whose glyphs are partly pale: the left part light blue, the top light pink, the left light grey, the right light blue
- `p10`: lists with ・, ●, ■, ①, 1. (an `<ol>`), (1), ○ and ◆, items wrapped under the text after their mark, a heading over a list and a lone ・ row in a paragraph
- `p11`: notes starting with ※ (under a price, ※1, ※ご注意…), rows starting with 米 (米を…, 米国…), footnotes' marks inside rows (※1, *1, 注1), in sans and serif and three sizes
- `p12`: speech bubbles in vertical text, columns starting with 米, ※ and ・

`p10` to `p12` were rendered by headless Chrome on Linux (Noto Sans and Serif CJK JP) at the emulator's size, `--window-size=412,1000 --force-device-scale-factor=2.625 --screenshot`, cut to 1080 pixels wide and to the page.

Their text was written for these tests.
