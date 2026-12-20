# Saved screens for tests

Screens saved in Hiroi (the overlay's *Save*, then *Saved screens → Share*) go here as they are, `….hiroi.webp`: a WebP of the screenshot with Hiroi's files in a chunk of its own (`HiroiWebp`). The ones here were saved as `….hiroi.zip` before 5.0.0 and turned into these, the screenshot encoded again as Hiroi does now (the same pixels). `SavedScreenFixturesTest` reads each one's `tree.json` as Hiroi reads screens now and checks that the app's boxes, where the text is from and the areas left out are still what it saved. Boxes that don't say where their characters are were checked by OCR before they were saved, and are only checked to have been kept as OCR placed them, cut to the part on screen, or left out. Only screens with a `tree.json` work: those captured with the accessibility service, not with the assistant.

`SavedScreenOcrTest` in the app runs OCR on each one's screenshot and checks that it reads the lines it saved, in the same places (`scripts/emulator.sh ocr-test`, on the emulator). Only screens whose OCR was done when they were saved, with PaddleOCR, count: the GitJournal note was read by ML Kit, Hiroi's OCR before. `PaddleOcrModelsTest` in core reads some of their screenshots too (`../ocr/truth.json`).

A change to reading screens that changes what one of these shows fails the test. If the change is meant, save that screen again with the new build and replace the file.

They hold everything that was on screen, its text and a screenshot, so adding one publishes it: only add screens of text you'd publish (Hiroi's own example page or test manga, Android's own apps, a sample book page) and web pages whose licence lets them be copied (Wikipedia's CC BY-SA, the Japanese government's PDL1.0), credited below. Not news sites or pages marked "All Rights Reserved", and not logos or mascots, which those licences leave out: scroll past them.

## Where they're from

Captured in the emulator (`scripts/emulator.sh start`, Japanese), web pages in the WebView shell.

Japanese Wikipedia, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/); the article's authors are in its history:

- `2026-12-06_22-22-37_WebView-Shell`: [富士山](https://ja.wikipedia.org/w/index.php?title=%E5%AF%8C%E5%A3%AB%E5%B1%B1&oldid=111984365) ([history](https://ja.wikipedia.org/w/index.php?title=%E5%AF%8C%E5%A3%AB%E5%B1%B1&action=history)), its infobox; the map is [Mount Fuji Relief Map, SRTM-1.jpg](https://commons.wikimedia.org/wiki/File:Mount_Fuji_Relief_Map,_SRTM-1.jpg) (public domain)
- `2026-12-06_22-23-34_WebView-Shell`: [富士山](https://ja.wikipedia.org/w/index.php?title=%E5%AF%8C%E5%A3%AB%E5%B1%B1&oldid=111984365), its introduction
- `2026-12-06_22-24-14_WebView-Shell`: [山梨県](https://ja.wikipedia.org/w/index.php?title=%E5%B1%B1%E6%A2%A8%E7%9C%8C&oldid=112032756) ([history](https://ja.wikipedia.org/w/index.php?title=%E5%B1%B1%E6%A2%A8%E7%9C%8C&action=history)), 歴史 → 先史時代; photos [Kai-Choshizuka-kofun №1.JPG](https://commons.wikimedia.org/wiki/File:Kai-Choshizuka-kofun_%E2%84%961.JPG) by さかおり ([CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/)) and [金生遺跡復元住居と配石遺構.JPG](https://commons.wikimedia.org/wiki/File:%E9%87%91%E7%94%9F%E9%81%BA%E8%B7%A1%E5%BE%A9%E5%85%83%E4%BD%8F%E5%B1%85%E3%81%A8%E9%85%8D%E7%9F%B3%E9%81%BA%E6%A7%8B.JPG) by 小池 隆 ([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/))
- `2026-12-06_22-24-55_WebView-Shell`: [吾輩は猫である](https://ja.wikipedia.org/w/index.php?title=%E5%90%BE%E8%BC%A9%E3%81%AF%E7%8C%AB%E3%81%A7%E3%81%82%E3%82%8B&oldid=111079144) ([history](https://ja.wikipedia.org/w/index.php?title=%E5%90%BE%E8%BC%A9%E3%81%AF%E7%8C%AB%E3%81%A7%E3%81%82%E3%82%8B&action=history)), 登場する人物と動物; photo [I Am a Cat Monument at Ochanomizu elementary school.jpg](https://commons.wikimedia.org/wiki/File:I_Am_a_Cat_Monument_at_Ochanomizu_elementary_school.jpg) by Miyuki Meinaka ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/))

Japanese government sites, [公共データ利用規約（第1.0版）](https://www.digital.go.jp/resources/open_data/public_data_license_v1.0) (PDL1.0):

- `2026-12-06_20-31-16_WebView-Shell`: 出典：「雨の強さと降り方」（気象庁ホームページ）（https://www.jma.go.jp/jma/kishou/know/yougo_hp/amehyo.html）
- `2026-12-06_20-32-03_WebView-Shell`: 出典：「時に関する用語」（気象庁ホームページ）（https://www.jma.go.jp/jma/kishou/know/yougo_hp/toki.html）
- `2026-12-06_20-32-54_WebView-Shell`: 出典：「歴代内閣」（首相官邸ホームページ）（https://www.kantei.go.jp/jp/rekidainaikaku/index.html）

A page of manga drawn for the tests (`scripts/make-test-manga.py`; the drawing and text are Hiroi's own, the font Noto Sans CJK JP under the SIL Open Font License), read by [mokuro](https://github.com/kha-white/mokuro) into `../mokuro/snow.mokuro`, in mokuro's reader ([reader.mokuro.app](https://reader.mokuro.app)):

- `2026-12-07_21-28-39_WebView-Shell`: with mokuro's text hidden, read with OCR (PaddleOCR): a box for each bubble
- `2026-12-07_21-30-04_WebView-Shell`: with *Always show OCR* on, mokuro's text in the page: a box for each of mokuro's blocks (`MokuroReaderTest`)

Android 15's Settings (AOSP, Apache 2.0): `2026-12-06_20-33-42_設定` (the top), `…20-34-50_設定` (ユーザー補助), `…20-35-26_設定` (ディスプレイ), `…20-36-53_設定` (日付と時刻).
