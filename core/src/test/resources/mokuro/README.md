# A volume of manga for tests

`snow/001.png` is a page of manga drawn for Hiroi's tests by `scripts/make-test-manga.py` (the drawing and its text are Hiroi's own; the font is Noto Sans CJK JP, SIL Open Font License). `snow.mokuro` is what [mokuro](https://github.com/kha-white/mokuro) 0.2.5 read from it, as it came out: its blocks, their lines and where each is, including the windows of the houses it took for text (これは, ピロロー). The bubble わかったよ / 行けばいいんだろ has its columns a character apart, as some scans have them.

Opened in mokuro's reader ([reader.mokuro.app](https://reader.mokuro.app), the folder or a zip of `snow.mokuro` and `snow/`) and saved with Hiroi, it's two of the saved screens in `../captures/`: with the text hidden (OCR reads the picture) and with *Always show OCR* on (Hiroi takes mokuro's text from the page). `MokuroReaderTest` checks that each block is one box there, and `PaddleOcrModelsTest` that OCR gives each bubble one box.
