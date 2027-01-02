# Changelog

What changed in each version of Hiroi, newest first. The app shows it under *What's new*, and the build takes Hiroi's version from the newest heading here, so a new version is a new `## X.Y.Z` heading at the top, with what changed under it.

The number says what an update means for you (semantic versioning):
- **Major** (2.0.0): something from before stops working until you do something about it, such as importing dictionaries, collections, settings or saved screens again, or a feature or card marker that's gone or fills a card differently.
- **Minor** (1.1.0): something new, or something that works differently, with nothing to redo.
- **Patch** (1.0.1): only fixes.

A change you'd notice in the app goes in a version of its own, or in the newest one if that one isn't built and installed anywhere yet. Changes only to the code's insides, the tests or the README don't need one.

## 6.33.0

- **A word's commonest reading comes first** in the results: 今日 is きょう before こんにち, 誰 だれ before だあれ, 他 ほか before た. Sorted by your lists' average, a reading that only one list had could come before the one every list has; now a list without a reading counts against it. Only the order of a word's own readings changes, and not if you sort by one list or none.

## 6.32.0

- **Writing practice: the kanji's part of each word's reading** is bold and in the accent colour in the words with it (○強 **べん**きょう), so you see at once how it's read there. It takes a kanji dictionary, such as KANJIDIC, for words with several kanji side by side. A word read as a whole (今日 きょう) has nothing marked.

## 6.31.0

- **More words on a kanji's card**: the words of your dictionaries with the kanji in them, anywhere in the word (人: 人間, 大人, 無人島), the commonest first as results are sorted, under those its kanji dictionary lists. The first 12 show; **+n** adds the next 100. A tap looks one up, and those in your deck are underlined in their colour. They come a moment after the card, so it opens as fast as before.
- **Faster searches inside words**: Hiroi keeps which words have which kanji, beside each dictionary, for More words, 語 and searches like `*人*`. It's made the first time it's needed, in a moment, and takes about 1 MB for a big dictionary.
- **Writing practice: the kanji's meanings and the three commonest words with it** as the cue, the kanji left out as ○ (*○強 べんきょう study*), so you see which one is meant; **More words** adds the next commonest. It's the default; a word alone, or the meanings and readings, are still there to choose.
- **Writing practice: a stroke that leaves no room for the rest is wrong**: written right, but so near an edge or so big that the character wouldn't fit in the box.
- **Writing practice: ‹ and ›** go back and forth through the set.

## 6.30.0

- **A folded result unfolds with a tap on its meanings in short** too, and when you choose another of its spellings.
- **A folded result shows its average rank**, on the right of its meanings in short (or its frequency lists' tags, without the average).
- **No more "not in Anki" tag**: ＋ Anki says it already. A word in Anki keeps its tag (✓ Mature, ✓ in Anki).
- **Words with a word (語): each line's kind** (勉強…, …勉強, …勉強…) **is in the accent colour**, so you see where each begins.

## 6.29.0

- **Each result's meanings in short under its word**: a line per language your dictionaries have it in, as the word in short shows them (🇩🇪 for German, no flag for English), also when the result is folded.
- **Only the first result is open to begin with**: the others, and the kanji after words, are folded to their word and meanings in short; tap one's header to open it. Not on the 漢字 tab or in a tile.

## 6.28.0

- **Conjugations, words with it and examples at the top of each word**, no longer under all of its definitions, where a word with many dictionaries took a long scroll to get to them. A verb's or adjective's kind is now the first of its tags, **godan verb ▸**, which opens its conjugation table; **語** (words with it) and **例** (examples) are on the right of the tags. Each opens under the tags, above the definitions, one at a time; a tap again closes it.
- **例 opens with the first example shown**, Immersion Kit's if it has one, else the first of the others, and **More examples (n)** for the next. Tatoeba's sentences on the phone are open when they're all there is. 例 only shows for a word that has examples.
- The dictionaries' tags saying how a word conjugates (*v5k*, *v1*, *adj-i*…) are left out of its definitions when its kind's tag says it.

## 6.27.0

- **A sentence you tap is translated by LFM2 first**: the sentences it's translating in the background stand still until yours is done, no longer beside it. On a phone with two fast cores that's 0.9 s rather than 1.7 s while the background is busy, nearly as quick as with nothing else to do. A sentence the background is at already gets its translation from there, no longer translated a second time.
- **LFM2's translation shows as it's written**: in the sheet, on the search page and on the Translate page, its first words after about a third of a second. It's grey until it's all there. Drawn over a box, it still comes all at once.
- **A tap on a translation still being made no longer starts it again.**

## 6.26.0

- **The kanji by Kanken level**: on the kanji page's first tab, now called **Levels**, **JLPT** and **Kanken** at the top switch between the JLPT's levels and the Kanken's, 10 to 1 with pre-2 and pre-1, coloured by your words and counted per level as before. The levels are the current ones (since the 2020 change) and come with the app, so no kanji dictionary needs to have them.
- **Practise a Kanken level**: **Practice** has **Kanken** beside **JLPT** under *From*.
- **A kanji's card says its Kanken level**: its **Kanji page** line has it after the JLPT level: N3 · Kanken 6.
- **Fixed: a tap on a level showed its kanji without its heading**, which was behind the bar of levels.

## 6.25.0

- **Practice: Hint goes on**: each further tap on **Hint** shows the stroke after it too, and they stay until you've written them. Each stroke shown counts as a slip.
- **Practice: a right stroke out of order is orange**, not red as a wrong one is, also in Recall's check.
- **Practice: ↶ takes back the last stroke** with Trace and Guided too, no longer only with Recall. A mistake made still counts.
- **The rank in kana shows less often**: the average rank tag and the word in short leave it out when it's over twice the spelling's, no longer only over ten times. 微笑ましい is just 6723, no longer 6723 · 38107㋕. Tap the tag for each list's ranks, those in kana among them.

## 6.24.0

- **A kanji's strokes show at once**: a kanji card shows its strokes drawn and its tree, no longer behind **Strokes ▸**, on the kanji page, in the results and for a kanji tapped in a word. The pencil beside the number of strokes practises writing it, in place of **✎ Practise writing it** under them.

## 6.23.0

- **Practise writing kanji and kana**: the kanji page has a fourth tab, **Practice**. Choose kanji (from your Anki words by their marks, a JLPT level, the words you looked up lately, or a text) or kana (hiragana, katakana or both, by rows of the table, or the look-alikes), then write them one after another, cued by a word with the kanji left out or its meanings, or by a kana's romaji, the other script or its sound. Each stroke is checked as you lift your finger, with the grey character to trace or an empty box, or all of it at the end (Recall); a wrong one shows red with the stroke meant dashed. At the end, how it went, and the ones not written right to practise again. No schedule: nothing is kept but your choices. A kanji card's **Strokes** row has **✎ Practise writing it**.
- **A kanji written in another accepted way counts**: KanjiVG's other forms of a kanji (written by hand as in 楷書, the shapes of other official lists, another stroke order that's in use, such as 主 with its vertical stroke last) are known to the Write tab's strokes too. Strict stroke order no longer says those are wrong, and tapping a kanji also says when a stroke doesn't look like the one it's taken for.

## 6.22.0

- **Words you have in Anki are underlined** unless you choose otherwise, instead of having a coloured background, so the text shows as it is. If you never chose a style, yours changes too: *Anki → Marks… → Display → Background* brings the background back.

## 6.21.0

- **Marked words beside each other are told apart**: a small gap is left between the marks of two words, over the screen and in the sheet, so words in the same colour no longer look like one. A word that goes on in the next line has none at the break.

## 6.20.0

- **Turn or scroll the page with one finger**: drag from outside the boxes to the edge of the screen. A tab comes out of the edge with what it will do: → at the left edge, ← at the right, a page down at the top, a page up at the bottom. Lift your finger once the tab is blue, or drag back for nothing to happen. Swiping with two fingers still works anywhere, on boxes too, and shows the tab as well. It needs the accessibility service, and the arrows Android 13 or later.

## 6.19.0

- **The rank in kana shows only where it matters**: the average rank tag and the word in short leave it out when it's over ten times the spelling's, as the word is then hardly ever written in kana. 先生 is just 485, no longer 485 · 24387㋕; 微笑ましい stays 6723 · 38107㋕. Tap the tag for each list's ranks, those in kana among them.
- **Hiroi no longer runs out of memory with a big Anki deck**: each time the home screen showed, the search for duplicates read every note at once, which with thousands of notes filled the memory Android gives an app. Hiroi then crashed wherever you were by that time, such as the kanji page's Write tab, or the warning about duplicates never came. Now it reads them a few at a time, and later only those added or edited since.

## 6.18.1

- **Reading the screen's text is faster**: about a quarter less time on a realme 11 Pro, for a page as for an area, and less work for the processor. Hiroi reads four lines at once instead of one after another. The text is the same.

## 6.18.0

- **Swipe up or down with two fingers to scroll the app below by a page**: from the bottom to the top for a page down, from the top to the bottom for a page up, and Hiroi opens again on what's there. It pressed ↓ and ↑ before, which scrolled little or nothing. It works from Android 11, with the accessibility service. Swiping left and right still presses → and ←.

## 6.17.0

- **Swipe with two fingers to turn the page**: it presses an arrow key in the app below (→ for a swipe to the left, ← for one to the right, ↑ and ↓ too), and Hiroi opens again on the new page. In mokuro's reader ← and → turn the page. Before, Hiroi did the swipe again on the app, which mokuro often didn't take for one. Two fingers therefore no longer scroll other apps as a finger would. It needs the accessibility service and Android 13 or later.
- Two fingers swiped with the distance between them changing a little are no longer taken for a pinch.

## 6.16.0

- **The round button can stay on the screen**: hold it, and the overlay closes but the button stays, over every app. Tap it to open the overlay on the screen as it is now, tap again to close it, so reading manga page by page no longer needs the power or accessibility button each time. Hold it, with the overlay open or closed, to remove it. It needs the accessibility service. Help has a section on it.
- **Tapping the round button closes the overlay.** Every box's text, which a tap showed before, is now **All text** among its icons (scroll the row).

## 6.15.0

- **Import several dictionaries at once**: pick as many zips as you like, or share them to Hiroi together. Each has its own line right under the import button, with how far it is, or why it failed.
- **A dictionary that's already here** no longer fails: its line shows both revisions and has *Replace*, which keeps its place and switch, and *Skip*. With several, *Replace all* and *Skip all*.
- **Updates show how far they are at the top too**: a line for each dictionary, and what a check found in a card under *Check for updates*, errors in red. One that fails no longer stops the others.
- **The home screen starts with what needs a look**, instead of its title and introduction: the service off, dictionaries missing, off or damaged, updates to them, failed imports, Anki that can't be reached, an unfinished card format, duplicates in the deck, what's new. Several take turns; swipe to go through them, tap one to deal with it.
- The weekly check for dictionary updates also runs when the home screen opens, not only the dictionaries page.

## 6.14.0

- **Pause videos while Hiroi is open is on by default**: the video playing below pauses when the overlay opens and plays on when it closes, without turning it on first. Music pauses too; turn it off in the setup screen of a profile you use while listening. Profiles where you set it yourself keep what you chose.

## 6.13.1

- **The average rank always has the one in kana beside it**: with *Average frequencies* on, a word's rank tag showed the average of its ranks in kana (㋕) only where that was lower than its spelling's, so 微笑ましい had none though its lists' own tags did. Now it's 6723 · 38107㋕, whenever a list ranks the word in kana.
- **The word in short has it too** (▮6.7k · 38k㋕), where only the spelling's rank was shown.

## 6.13.0

- **🔊 says every word**: when no audio source has a recording of a word, the phone's Japanese voice reads it (its reading) instead of nothing being played, and 🔊 gets a small ⚠, in the results and in the word in short. The fallback sound (a click or a bloop) now plays only when there's no voice either. Cards' `{audio}` still takes recordings only.
- **Read aloud**: a box's icons have a speaker, which reads the whole box in the phone's Japanese voice, or only what you marked with the handles, *Select all* or in the sheet's text. Tap it again to stop; it also stops when you open another box or close the sheet.
- **The phone's voice is found on newer Android**: Hiroi didn't ask Android to see the text-to-speech engines, which Android 11 and later can hide, so it could say there was no Japanese voice where there is one.

## 6.12.0

- **A back arrow on every page**: the search page, Translate, the kanji page, *Lookups*, *Saved screens*, *Mark words from Anki* and *Anki card templates* have ← in their title bar, as the settings pages do. It leaves the page at once, where Back on the search page first goes back through your searches and the words looked up in definitions.
- **Long-press Anki's icon in the word in short** for the card dialog (the sentence, the picture, tags, deck…), as long-pressing ＋ Anki or Open in Anki in the full results does.

## 6.11.0

- **A picture's description no longer takes the place of the text in it**: some apps describe a picture for screen readers with the text it has (Instagram's posts), which gave one box over the whole picture and none for each text. Now OCR's boxes are all there, on top, and the description keeps a box of its own around the picture, dotted in orange with *ALT* in its corner: tap it where there's no other box to read it. Its translation shows in the panel, not over the picture.

## 6.10.0

- **OCR leaves Hiroi using less memory, and imports and lookups are quicker**: after reading a screen Hiroi kept about 260 MB for OCR until it was closed; now it keeps about half, as fast as before. Importing a dictionary takes about half the time it did on a computer (Jitendex 4 s instead of 7 s, a dictionary in one big file such as Wadoku half) and two thirds on the phone, and a lookup on the phone about 0.85.
- **Hiroi for Linux reads the screen faster**: its OCR runs on ONNX Runtime, as the phone's does, reading a screen in about 0.6 of the time; the program is a third smaller (ONNX Runtime comes with it in the packages).
- **LFM2 translates a little faster on newer computers**: on a processor with AVX2 (most from the last ten years) Hiroi for Linux uses llama.cpp built for it, about 7% faster a sentence; older ones keep the version they had.

## 6.9.0

- **LFM2 translates faster, with the same translations**: it now translates up to four sentences at once, so the screen's sentences in the background are there sooner (on a computer about a third less time for 38 sentences), and reads the start of its prompt only once. A sentence you ask for (the panel, a box long-pressed or right clicked) joins those being translated right away instead of waiting for them, and the box you tap is translated next in the background, the others from the top of the screen down. Each sentence's translation is exactly what it was, and LFM2's is shown even where Firefox's models had translated the sentence first (in the panel, say), which kept LFM2's from showing. On the phone LFM2 uses only the fast cores (the slow, frugal ones held the others up), and phones from about 2022 on use their processor's faster matrix instructions (i8mm). It takes about 80 MB more memory while it's loaded.
- **Translations into more than one language**: *Settings → Translation* has *Also into*, German unless you choose otherwise. Each of those languages gets a line of its own under the translation in the panel and on the search page (on Linux a 文A button of its own in the panel), translated when you tap it; Firefox's models are downloaded for each. The first language, *Translate into*, is still the one translated into in the background, by gestures, on the whole screen and for cards.
- **A list read with OCR is a box per item**: a list in a picture or an app's image (・, ●, ■, ①, 1., (1)…) was one box with the heading over it, or with the paragraph under it, so a card's sentence ran from one item into the next. Now each item is a box of its own, with its wrapped lines, as an app's lists already were; a lone ・ in a paragraph doesn't split it, and speech bubbles are put together as before.
- **※ is read, and a note is a box of its own**: OCR's recognizer doesn't know ※ and left it out (※1 read as 1), and a note under a price ran into the text around it. Hiroi now tells ※ from its shape (an X with four dots, not 米, so 米国 stays 米国), keeps it, and makes a line starting with it a box of its own; a ※1 inside a sentence stays in it. ○ and ◆ at the start of a list's items are read too, instead of 〇, ● or nothing.
- **Kanji written by hand can be found two more ways**: ⋮ beside the Write tab's box chooses Google ML Kit (as before), *Strokes (KanjiVG)*, which compares your strokes with each kanji's stroke order in Hiroi itself, or *OCR model (PaddleOCR)*, which reads what you wrote as a picture, as the screen is read. Neither needs a download. With the strokes, *Strict stroke order* puts kanji written in their order first, marks those written wrongly in red, and tapping one says which of your strokes were out of order, the other way round, too many or missing, showing them in red and the kanji's strokes dashed.

## 6.8.0

- **Zoomed in, a drag on a box moves the screen**: on a page full of boxes there was no room left to move it with one finger. Now one finger moves it from anywhere but the box open in the sheet, whose words it still slides over; tap a box to open it there.
- **An app's icons are no longer read as text**: OCR took icons for characters, such as the back arrow over a photo in the camera (or in Settings) for 个, and drew them over the screen. Small buttons that the app names for screen readers (back, *Share*, *Delete*) are now left out, as the status bar is.
- **Hiroi opens over the camera on the lock screen**: with the camera opened from the lock screen (double-pressing power, or the lock screen's shortcut), Hiroi opens over it without *Open on the lock screen*, the phone staying locked. With *Open on the lock screen* on, the overlay now shows over the lock screen too, instead of only once the phone was unlocked. While the phone is locked, Hiroi doesn't use Anki (no ＋ Anki or Open in Anki, nothing sent to it), and Save and Profile aren't among the round button's icons; unlock the phone and they're back, without closing Hiroi.
- **Links in dictionaries work**: a dictionary's link to a web page (Wikipedia, in some dictionaries' entries) showed as plain text, and a tap on it looked up the word under the finger. Now it's a link, underlined in the accent colour with ↗ after it, and a tap opens it in the browser, on the phone and on Linux. Links to other words look them up, as before.
- **The word in short keeps 和独大辞典 (Wadoku) short**: its German line is the first gloss of each of the word's meanings (*🇩🇪 der Hund; der Spitzel*), without the romaji, the word written again, its word class, notes in brackets, compounds and examples that came before or with them. A word it only refers to shows as *→ 行く*. `{glossary-summary}` on cards gets the same line.

## 6.7.0

- **LFM2 comes with Hiroi for Linux**, as it does on the phone: its translation model (230 MB) is in the packages, so it translates right away, offline, with nothing to download first. If you downloaded it before, *Settings → Translation* can delete that copy.
- **The app for the phone is smaller**: the release APK leaves out the emulator's libraries and the code nothing uses.

## 6.6.1

- **A kanji tapped in the word in short opens its card at the top of the results**: the card sometimes showed only its end, or not at all, and needed scrolling up. It's now at the top, and stays there while the sheet slides up and the results finish, until you touch them.

## 6.6.0

- **Hiroi runs on a core written in Rust**, on the phone and on Linux: the same dictionaries, results, cards, marks and settings, faster and in less memory. On the phone lookups take a third to half the time, importing Jitendex about half, and OCR a little less than before; the overlay uses about a fifth less memory. Dictionaries, collections, settings backups and saved screens stay as they are.
- **The Dictionaries page says which dictionaries are damaged**: a dictionary whose file can't be opened or is cut short shows a note saying so, and lookups leave it out instead of failing. Delete it and import it again.
- **Hiroi for Linux is a new app** with the same features, on GTK 4 and WebKitGTK: the deb and rpm are about 33 MB instead of 119 MB, and it reads the settings and data the earlier one kept. The menu entry and its shortcut stay as they were.
- **Holding a finger outside the boxes hides the box's sheet too**: with a box open, the sheet with its icons and its word or results fades away while the finger's held, and the screen moves back down where it was, so the whole screenshot shows as it is; lifted, it's all back. Held and dragged on to read an area, the sheet stays away until the finger's lifted.
- **Marks** may say *changed since the last sync* once after the update: the sync is worked out a little differently now. Sync once and it's gone.

## 6.5.0

- **Kanji boxes and conjugation tables styled from the note type**: with *Dictionary styles once in the note type* on, `{kanji-glossary}` and `{conjugations}` no longer carry their styles inline in every card. Their elements keep their classes (`kanji-card`, `kanji-source`, `conjugation-table`…), and the styles go once into the note type's section with the dictionaries' stylesheets, as the sheet `hiroi`, so the note type's Styling can change how they look. Cards look as before once the note type has the section (Hiroi puts it there with *Let Hiroi update the note type's Styling*, or copy it with *Note type CSS…*); cards made before keep their inline styles. With the option off, nothing changes.

## 6.4.2

- **The word in short shows the word's own mark**: 大麦 said *● Mature* when only 大 was in Anki, as the text marks that part. It now says what the word's Anki tag in the results says, so nothing for a word you don't have.

## 6.4.1

- **A basic kanji's card no longer lists its strokes as parts**: for a kanji that's a part of others but has no smaller parts, such as 子, the card showed JPDB Kanji's *漢字分解 乛 亅 一*. It now shows only *Used in* (字, 好, 学…), as for kanji whose parts Hiroi knows.

## 6.4.0

- **The word in short shows each language's meanings**: with an English and a German dictionary, a line of each, the German one with 🇩🇪 in front (on Linux, *DE*), when the word is in both; only the one it's in otherwise. Japanese definitions show only for a word with no others.
- **`{glossary-summary}` for Anki cards**: the same lines, with *DE* in place of the flag, of the meanings you marked if you did; put it before `{glossary}` for a summary at the top. Its classes (`hiroi-summary`, `hiroi-summary-line` with the language in `lang`, `hiroi-summary-language`) let the note type's Styling hide or style it. `{glossary-summary-plain}` is the same as text.
- **The word in short is a line shorter**: *Pull up for it and 3 more words* is gone; pulling the sheet up still shows all of it.
- **The round button's icons stand out**: the row beside it has a faint outline, so it's told apart from what's under it.
- **Wadoku and JMdict in German are in the DE tab**: dictionaries whose index.json doesn't say their language (both Wadokus, JMdict in languages other than English) are told by their title (和独, German), so they're no longer in the EN tab, and the word in short gives them a line of their own. A dictionary you put in a language's tab yourself counts as that language.

## 6.3.0

- **文A shows whose translation the screen has**: a sparkle at its top right once it's LFM2's, the better one. While LFM2's translations are coming in (held, or in the background after a tap), the sparkle is hollow and a ring round the icon fills; once they're all there, the sparkle is filled. Without a sparkle, the screen has the services' translations alone.
- **The word in short underlines its kanji**: tap one to pull the sheet up with that kanji's card open in the results, as tapping it in the results' headword does.

## 6.2.1

- **Vertical text whose characters are partly pale is read**: where part of each character is a light colour, such as a radical in light blue or grey, OCR saw only the dark part, so a column like 雨の日は図書館で… read as 雨のヨまヨで争かこヨ…. Now it reads such columns whole. Other text is read as before and no slower; only a column with pale parts takes about as long again.

## 6.2.0

- **A word already in Anki is told apart from one to add at a glance**: Open in Anki is now the card with a star and a ✓ where ＋ Anki has its ＋, in green, in the results, the word in short and on Linux, while ＋ Anki stays in the accent colour.

## 6.1.0

### Hiroi for Linux catches up with the phone's overlay

- **Join** (J) joins the blocks you click next onto the one in the results, for a sentence split over speech bubbles or lines; the word is looked up again in the joined text, so its sentence goes on into it.
- **Translate the whole screen**: the toolbar's 文A (Shift+T) draws every block's translation over it, in its colours, as the phone does; a right click translates just one block.
- **← and → go on into the next block** past a block's last word, in the phone's reading order, passing over punctuation and words the dictionaries don't have.
- **Zoom** with the wheel, a pinch or a double click; zoomed in, a drag outside the blocks moves the picture, and ← and → move it along with the words.
- **Share** in the results sends the word, its sentence, the block, all blocks or the translation to Copy, DeepL, ChatGPT and the other share targets, set in *Settings → Sharing* or brought by a backup from the phone.
- **Profiles for apps**: the overlay uses the profile of the app whose window was in front (KDE, Sway, Hyprland, X11); its profile menu picks one for that app or makes a new one, and *Settings → Profiles → Apps…* lists the apps.
- **The word under the mouse in short**: rest the mouse on a word to see its reading, mark, frequency rank, conjugation and first meanings beside it.

## 6.0.0

- **Keep Hiroi open when you switch apps is gone**: it was meant to bring the overlay back when you went back to the app it was open over, but it didn't work reliably, as some phones close Hiroi when you switch apps. Leaving Hiroi with Home, Recents or another app no longer brings it back; hold the power button to open it again.

## 5.9.0

- **Results are sorted by the average of your frequency lists**: the harmonic mean of each list's rank, the number the average frequency tag shows, instead of one list alone. A word only some lists have is ranked by those. So are the words on a kanji card, *Words with it*, the words a search is the start of and the kanji page's common words.
- **Choose it or one list** under *Results → Result sorting*: *Average of the lists* is the first choice after *none*. If Hiroi had picked a list for you (the first one with frequencies), it now sorts by the average; a list you chose yourself stays chosen, unless it was that first one, so choose it again if you want it.
- **Ranks in kana (㋕) count only where they should**: JPDB's and Jiten's lists also rank a word written in kana (上手い 3055, and 740㋕ as うまい). The kanji cards' words, *Words with it*, the words a search is the start of and the kanji page's common words now go by their spellings' ranks only, so 上手い no longer comes before words more often written in kanji; *Rank words in lists by how common they are in kana too* (under *Result sorting*) brings back the old way. Results count them for text in kana, not for text with kanji, and so does the word in short's ▮ rank.
- **The average frequency tag shows the rank in kana beside it** when a word is mostly written in kana: *3298 · 520㋕* for 上手い. Its number is now the mean of the spelling's ranks.
- `{frequency-sort-rank}` on cards follows: the average rank, or the chosen list's, by the same rule.

## 5.8.0

- **Swiping reads on into the next box**: swiping sideways over the sheet past a box's last word goes on to the next box's first word, with a light tick, and back past its first word to the box before, so a page or a manga's speech bubbles read through without tapping each one. Boxes go in rows from top to bottom, from right to left where most of a row is vertical text (manga, a novel), else from left to right; zoomed in, the screen follows the word, into the next box too.
- **Sliding over the text works zoomed in**: a finger put down on a box slides over its words as it does zoomed out; one put down outside the boxes, or two fingers anywhere, move the screen about.

## 5.7.0

- **Hiroi for Linux**, a desktop app of its own beside the phone's: it reads the screen with OCR, as the phone does in apps without accessibility (Linux has no accessibility mode for it), and shows it frozen, full screen, with a box around each block of Japanese. Click a word for its results beside it, with ＋ Anki to desktop Anki through AnkiConnect; drag over text to read that area again; ← and → for the next word; 文A to translate the block (by online services); Esc or a right click to close. **Furigana**, **brackets** under the words and **marks** of the words you have in Anki show over the screen as on the phone (the overlay's あ, [ ] and ●, or F, B and M), the marks synced from desktop Anki with your rules and field script.
- **Reading the screen** is bound to a shortcut (`hiroi --capture`, or the menu entry's *Read the screen*), and Hiroi stays in the **tray** in the background, its menu reading the screen, opening a picture or quitting. On KDE, KWin takes the screenshot itself for an installed Hiroi (about 0.2 s), and the overlay opens on the screen in front; otherwise Spectacle, grim, GNOME's screenshot portal or X11.
- **Its window** has Search (Back goes back through the searches), the Kanji page (the JLPT grid and the radicals, coloured by your words), the dictionaries (Yomitan zips, the collection from the phone, and exporting it), Anki (deck, note type, fields, duplicates, screenshots, Yomitan's templates), Marks (rules, fields, field script, sync), Screen (how it's taken, the shortcut, Open a picture and saved screens), and Settings (results, Tatoeba's example sentences kept offline, audio, translation by online services, profiles, a theme that follows the desktop's light or dark, and settings backups to and from the phone). First made for KDE Plasma on Wayland.
- **Packages** with their own Java runtime: `scripts/install-linux.sh` installs it for you, `scripts/package-linux.sh` builds a .deb, an .rpm and an AppImage.

## 5.6.0

- **Anki's buttons are icons**: ＋ and a card with a star adds a card, the card alone opens the word's notes in Anki, with their number if there are several. A word already in Anki shows only that, no more *＋ Anki again* or *Replace*; long-press it for the card dialog to add another, replace or overwrite. In the results and in the word in short.
- **The word in short shows its frequency rank** (▮480, ▮12k) where it fits on the line.
- **Holding a finger outside the boxes hides the round button too**, with its icons, so the screen shows as it is until you lift it.
- **Tap the word again for all of it**: with a word in short at the bottom, tapping the same word on the screen once more pulls the sheet up to its results, instead of looking it up again.
- **Pull the results down to slide the sheet back**: with the results at their top (the first entry showing), dragging them down slides the sheet down to the word in short, as its handle does. Scrolled further, they scroll as before.

## 5.5.0

- **The dictionaries' tabs in the sheet are a small icon** among the box's icons, instead of a line over the results: 📚 and how many results there are, or the tab you chose (🇺🇸 5). Tap it for the tabs, each with its count, and pick one; it stays chosen for the next words, as before.
- **The word in short shows its mark's name only if it fits** on the line; a long word gets just the dot instead of a line cut short.

## 5.4.0

- **Brackets have an icon of their own** among the round button's icons, apart from Furigana, and it's one of the three showing: **文A**, **Brackets**, **Marks**, then Furigana and the rest as the row scrolls.
- **Brackets, Marks and Furigana are about the screen**: a tap shows or hides theirs over the screen, and a box's text in the sheet keeps its own. Held, each one's menu switches the sheet's (*In a box's text, in the sheet*). By default the sheet's text has brackets and furigana and the screen has neither; marks are in both. Marks' *On the screen* can also be *In no box*, only in the sheet, and the round button's ring still counts them. If you had furigana switched off, the sheet doesn't show them either.
- **The round button's icons are always out**, to its left, or to its right when it's on the left of the screen, never above or below it. **A tap on the round button shows every box's text** (All, no longer an icon of its own), with a small faint corner after each box's text so you see where one ends; with no boxes, it shows the stats. It starts in the bottom right corner.
- **The word in short says which mark it has**: *● Learning* after its reading, the rule's name beside the dot. The dot was sometimes wrong, the colour of a word next to it (green for a word not in Anki), and is now the mark on the word itself.
- **Tapping an icon such as OCR only no longer scrolls the round button's icons back** to the first three.
- **Calmer OCR**: no more light sweeping over the pictures while OCR reads; the round button's ring spins, and the lines found are outlined faintly until they're read. **Thinner brackets** under the screen's words.

## 5.3.1

- **A word that's only another spelling of your note's word no longer looks like a note of its own** in the results. With ほぐす written in kana and a note for 解す, whose dictionary entry lists ほぐす among its forms (which the marks' default field script adds), ほぐす's Anki tag said **✓ Learning** as if you had a note for it. Now it says **● Learning · 解す**, plainer, the dot in the rule's colour, and tapped, that ほぐす is one of its other spellings. ＋ Anki adds ほぐす as for any word not in Anki, and the ⚠ by its card button can say that 解す is in Anki. In the text, ほぐす is still marked as known.

## 5.3.0

- **A zoomed-in screen glides**: swipe it with one finger and let go, and it keeps moving, slowing down, as a list does, so crossing a page zoomed in far takes a swipe or two instead of many short drags. Put a finger down to stop it; that touch doesn't tap a box.

## 5.2.1

- **Holding a finger outside the boxes shows the screen as it is**: no boxes, the app's text's as well as OCR's, and no marks, furigana or highlighted word, besides OCR's text and translations as before, until you lift it. It works on any screen now, not only where OCR found text or something is translated. With the boxes hidden until tapped, it still shows where they are.

## 5.2.0

- **A box opens as a sheet from the bottom**, as in Google Lens, instead of a panel that moved about: tap a word and the sheet shows it in short, in a line: the word, its reading, a dot in its mark's colour, 🔊 and + Anki, then how it's conjugated and its first meaning, without tags, dictionary names or numbers. Tap it or pull it up for all of it (the box's text, its translation, all the results); pulled up, it stays so for the next word you tap. Slide it down (or Back) for the short view again, and once more to close it. The screen moves up so the box you tapped stays above the sheet, and back down when it closes; drag outside the boxes to move it further while the sheet is open. The panel can no longer be dragged and parked per app.
- **The box's icons are in a row at the top of the sheet** that scrolls sideways: Copy, Select all (new), 文A (the box's translation drawn over it, as holding the box does), Share, ✎, Join, Read again and Hide, with the round button at the right end, where the thumb is.
- **Handles on the word looked up**: the word highlighted on the screen has a handle at either end. Drag one to choose what's looked up: a shorter word than the one found (日本 in 日本語), or one starting elsewhere; the text under your finger is magnified, and the sheet shows the word under it in short. Dragged further than a word, it selects the text for Copy and Share. Only in boxes that say where their characters are (the app's text, OCR's lines).
- **Boxes drawn around their lines, faintly**: a box is outlined around its lines (a column's, in vertical text), joined into one shape, as Google Lens marks text, instead of as a rectangle, and the outline is thin and faint. The box tapped is outlined more strongly, never filled, so marks' backgrounds show as they are.
- **The round button's icons are always out**: three next to it (文A, Furigana and Marks, once Anki has synced), the rest as you scroll the row (Read an area, All, Save, Read the screen again, OCR only, Stats, Profile, Compare); it starts at the three again each time. Tap the round button to put them away.
- **Marks and Furigana switch with a tap**, and their icons show whether they're on; hold them for their menus as before (Furigana comes back on as it was: over the words not in Anki, or all).
- **LFM2 translates in the background**: as soon as Hiroi opens, every box that's a sentence (not a button's word) is translated by LFM2, one after another, the box you tap first. Where LFM2's translation is there, it's shown instead of Firefox's models', by 文A, in the sheet and over the boxes, and a Firefox translation shown already is replaced when LFM2's comes; a service you chose (DeepL…) isn't. *Translate with LFM2 in the background* under Translation, on by default where LFM2 runs.
- **While OCR reads**, a light sweeps over the pictures, and the lines it has found glow where they are until they're read.
- **What else a character may be**: correcting an OCR box's text (✎), the characters beside the cursor offer what OCR thought they might be instead, a tap putting one in place (ねえ → ねぇ, 日 → 曰, ー → 一), and what OCR read, to put it back.

## 5.1.0

- **Vertical text at a slant is read whole**: a column turned by up to 40° (a sign or a book's spine photographed at an angle, a speech bubble drawn at one) is read turned upright, as rows already were, instead of in pieces or not at all: on the test pages turned 6°, OCR read 3–45% of the columns' characters, and now 99–100%. Its text is drawn turned as it is. A column that's upright stays upright, even one whose …… or 、 make it look slanted.
- **A long row turned only slightly** (1–2.5°) is read turned upright too: whether a line is turned upright is now by how far its far end strays across it, not by its angle alone.
- **Short words at a slant**: a word of a few characters on a sign or a sticker in a photo (出口, 新作, 駅, the column 入口) is read turned as the lines near it are, or, with none near it, as it leans itself, if that reads better than upright. It's drawn turned, in the colours of the sign it's on (white on green, not green on white over the sign), and 入口 in a sign's box is no longer read as 合.
- **Steeper text**: rows and columns turned by up to 40° are read turned upright, instead of up to 30°. On the test pages turned 30°, OCR now reads 89% of the characters (was 23%), and turned 38°, 86% (was none).
- **Boxes turned with their text**: the dashed box around text read at a slant is turned as the text is, and a tap goes by the turned box, so on a photo at a slant the boxes of lines close together no longer overlap.

## 5.0.0

- **Saved screens are pictures**: a saved screen is now a WebP of the screenshot (`….hiroi.webp`) that any gallery or image viewer shows, with what Hiroi read in it, instead of a zip. Saved screens from before (`….hiroi.zip`) can't be imported any more, and the screens already saved on the phone are gone with this update. Chats that make pictures smaller before sending them drop what Hiroi read; send a saved screen as a file to keep it.
- **Exports go through the share sheet**: saved screens, settings and the marks' settings had a choice between saving to a file and sending to an app. Saved screens (*Share*, each as its own file) and settings now go straight to the share sheet, where file managers, Drive and chats take them. Only the dictionary collection, which can be gigabytes, can still be saved to a file directly.
- **Open pictures with Hiroi**: share a picture to Hiroi, or open one with it, and it opens in the overlay, read with OCR, as *Open a picture* does. A saved screen opened or shared that way goes under *Saved screens* and opens in the overlay; several shared at once go under *Saved screens*. *Saved screens → Import…* takes any picture too, read with OCR and saved as a screen.
- **Settings backups have your comments and lookups**: *Export settings* writes `hiroi-settings-<date>.zip`, with the settings, your comments on words and the history of lookups and cards. Importing one adds the comments and lookups to those on the phone (a word's comment in the file wins). Settings files from before (`….json`) can't be imported any more. A settings file can also be opened with Hiroi, or shared to it.
- **The marks' own export and import are gone**: the marks' settings were in the settings backup already, which is now the one way to move them. AnkiMark's settings files can no longer be imported.

## 4.29.0

- **The word you type is among the tiles on the search page**: typing a word (はし) showed the tiles of the words it starts first, and the word itself (橋, 箸, 端) only below them, often under the keyboard. It's now the first tile, outlined, and tapping it scrolls down to its entry. Up to five such tiles show, or four and *+3 more ↓*; a conjugated form shows the word it's a form of (食べた: 食べる, « -た).
- **A tile's tap searches its word**: tapping one of the words a search starts (走る under はし), or a tile of a search in English, no longer opens it inside the grid. The search box gets that word, and only that word's results show. The tiles no longer carry their whole entry hidden, nor ask Anki about their word, which makes each search quicker while you type.
- **Back goes back through your searches**: Back on the search page goes back to the search before, with its text in the box and its results scrolled where you left them, instead of leaving the page. Typing on or deleting back counts as the same search, and clearing the box with ✕ keeps the search it had. Back leaves the page once there's no search before.

## 4.28.2

- **A clearer Furigana icon** among the round button's icons: an あ over the bracket *Split into words* puts under a word, instead of a line over a box.

## 4.28.1

- **Closing an overlay Keep Hiroi open brought back returns to the app**: opened by holding the power button, left and brought back by going back to the app, the overlay came back over the home screen (with a picture of the app), so closing it showed the home screen instead of the app.

## 4.28.0

- **Hold power again to close Hiroi**: the assistant gesture (holding the power button, or swiping up from a bottom corner) closes the overlay when it's open, from the overview or a box, as holding the round button does. It used to keep the frozen screen, or read a live one again; *Read the screen again* among the round button's icons does that. Left open with Home (*Keep Hiroi open*), it still comes back as it was.
- **The round button starts in the bottom right**, where the thumb reaches it, wherever no corner hides less text; it used to prefer the top right. The Undo bar after *Save* then shows at the top, away from it. A place you dragged it to for an app stays.
- **The round button in a box's row is at the right**, after Share, instead of at the left.

## 4.27.0

- **How well you know a word, in its Anki tag**: a word your marks know shows its memory level as dots, *✓ Mature ●●●●○○*, by FSRS stability: under a week, 1–3 weeks, 3 weeks–2 months, 2–6 months, 6 months–1 year, a year or more (by interval without FSRS), and *· due* when a card is due. Tapped, the tag also says whether it's in learning steps, whether its chance of recall is low and whether it's a hard word for you. The sync finds it with about 11 more searches; *Show how well you know a word* in the marks settings turns it off.
- **Stability rules among the examples**: *Solid (FSRS)* `prop:s>=60` and *Long-term (FSRS)* `prop:s>=365`, to colour words by stability too.

## 4.26.0

- **The average frequency tag is shorter**: it's a bar-chart icon and the number, without *Rank* or the *+3* counting the lists. Tapped, it still shows each list's tag, with a − to hide them again.
- **No average of one rank**: a word with a rank in only one list (the others counting occurrences) showed that rank as the average. It now shows each list's tag.

## 4.25.0

- **A word's other forms are only those Jitendex lists**: a word's other spellings, shown with it and checked for the ⚠ *Already in Anki as another form*, came from any dictionary that numbered entries alike. 漢検漢字辞典 lists homophones together (まく: 撒く, 巻く, 蒔く, 播く…), so 撒く showed them as its spellings. Now they come from one dictionary only, the primary dictionary if you set one, else the first word dictionary in your list that numbers its entries (Jitendex or JMdict): 撒く has none, 巻く has 捲く.
- **Babylon's definitions join their word**: a definition without a reading, such as Babylon's, showed a second time on its own as another spelling (迫る after 迫る【せまる】). It now shows once, with the word. When the term has several readings, it joins the one its definition gives (*Hira=せまる*): Babylon's 上 is with 上 read うえ.
- **A reading in katakana joins the same in hiragana**: Babylon's 寿司 read スシ was a result of its own beside 寿司 read すし; it's now one result, read すし. Readings Jitendex lists itself stay apart, as 煙草's たばこ and タバコ.
- **No ⚠ for a word that's in Anki itself**: the ⚠ only shows when another spelling is in Anki and the one shown isn't. Adding a card for it hides the ⚠.

## 4.24.1

- **Keep Hiroi open comes back every time, as you left it**: switching back to the app soon after leaving it, before Android had put the overlay away, didn't bring it back, as it seemed you'd never left. Opened by holding the power button (as the assistant), it came back as a new overlay on the screen read anew, without the word you were looking at, while the one you left stayed behind. It's now the same overlay, frozen screen, word and results and all.

## 4.24.0

- **A long-pressed box translates while you still hold it**: its translation (the three dots first) shows as soon as the press counts as long, no longer only once you lift your finger. Dragging on from there still marks an area for OCR to read, and the box goes back as it was.
- **…and with LFM2**: a box long-pressed is translated by LFM2, the better, slower model, rather than Firefox's models, whether or not it's among your services, where this Hiroi has it and the phone can run it. *Translate the screen* still uses your services unless you hold its 文A.

## 4.23.2

- **A note OCR placed is a box per paragraph**: a note in an app that doesn't say where its characters are (GitJournal, a Flutter app) was one big box over all of it, even with empty lines between its words, once OCR had found where its text is. It's now split into paragraphs as other text is.

## 4.23.1

- **The bar back to the results before works every time**: after looking up words in definitions two or more deep and going back once, tapping the *‹ word* bar at the top did nothing (the Back button still worked). The tag saying how many of a word's notes have contexts had the same problem.

## 4.23.0

- **Long-press a box to translate it**: its translation is drawn over it, as *Translate the screen* draws every box's, and a long press again brings back the Japanese. With the screen translated, a long press shows that one box's Japanese instead.
- **Join is a button**: long-pressing a box no longer joins it. **Join**, in a box's row of icons, outlines the other boxes with a +; tap them in reading order to add them, and the tick when you're done.
- **A translated box stays translated when tapped**: the panel opens with its translation already shown, under the Japanese you look words up in. A word under your finger isn't looked up there, as it's the translation's.

## 4.22.0

- **Back to the word you looked at**: after tapping a word in *Words with* (or a kanji's word, or *All ›*) and going back with **‹**, the results show again at that word, underlined, instead of at the top. The words of a list you've already looked up are greyed, so you can go on with the next one. After a word looked up in a definition, going back also returns to where you were, which went to the top too.

## 4.21.0

- **Replace makes the note the card, as if it were added anew**: replacing a note not studied yet (the *Replace* button) gave each field the card's value only where that wasn't empty, so the note kept old values the card left out, its old sentence among them, and its tags and deck. Now every field is the card's, empty ones too, whatever the field's overwrite mode, and the note gets the card's tags and deck (not with AnkiConnect Android, which can't change those). It stays the same note.
- **Overwriting without a sentence takes the old one off**: **Overwrite** with **Add without a sentence** left the note's old sentence where it was, as the field's overwrite mode keeps a field the card leaves empty. The fields made only of the sentence (`{sentence}`, `{cloze-prefix}`, `{sentence-furigana}`, `{sentence-translation}` and the like) are now emptied, unless their mode is *Skip*.

## 4.20.0

- **Hold 文A for LFM2**, the better, slower translation: holding **文A** among the round button's icons translates the whole screen with LFM2 (about a second a box, the boxes one after another), also over a screen translated already; hold it again, or tap it, for the screen as it is. Holding **文A** in a box's icons translates the box with LFM2. Neither needs LFM2 among your services. Holding the box's 文A no longer opens a menu of services: long-press the translation itself for that.
- **Share the translation**: Share has **Translation** beside Word, Sentence and Box, to copy or send the box's translation; if it isn't translated yet, choosing it translates it.
- **Share no longer has *Edit targets***: the share targets are edited under *Settings → Sharing → Share targets*.

## 4.19.0

- **Send a screen to an app from the overlay**: hold **Save** among the round button's icons to send the screen, as its saved-screen file (`.hiroi.zip`), to an app from the share sheet: a chat, Drive, a file manager. It's sent once OCR has read it, without being kept under *Saved screens*.

## 4.18.0

- **Search only some dictionaries**: 📚 beside the search page's box chooses the dictionaries to search, one by one or all of a tab's (国語, EN, 名前…) at once. The search then looks in nothing else, so a small dictionary's words are no longer crowded out of the maximum number of results by the others, and a name dictionary on its own shows its names. Cards get only those dictionaries' definitions, as shown. A line under the box says which are searched, with **All dictionaries** to go back; leaving the page goes back too.

## 4.17.0

- **A kanji's words, the commonest first**: on the kanji page's List, the common words in a kanji's row are now the commonest by your frequency list, of those that start or end with it. Before, they were mostly the shortest, so rare words came before common ones. On a kanji's card, the words the kanji dictionaries list are also sorted by your frequency list, with several dictionaries' words as one list.

## 4.16.1

- **An editor you're only reading in shows its boxes**: in apps that keep the text field focused after the keyboard closes (notes apps, Flutter apps), the overlay opened right on the whole field's box with the word at the cursor looked up, as if you were typing. It now does that only when the keyboard was up; otherwise the field's text gets boxes like any other text, a box per paragraph where the app reports where its characters are.

## 4.16.0

- **Help shows how**: its sections have screenshots and short animations of Hiroi in use: tapping a word, sliding a finger along a sentence, joining boxes, reading an area, the round button's icons and a box's panel. They play while their section is open, unless Android's animations are off; a tap stops or starts one. The round button's section has a line for *Read the screen again*.
- **Try it is a section of Help**, opened and closed like the others. Step 5 on the home screen opens Help at it.
- **No more Import example dictionary**: Try it's sentences are looked up in the dictionaries you imported. An example dictionary imported before stays until you delete it.

## 4.15.0

- **A kanji looked up alone has the overlay's kanji card**: on the kanji page, written by hand, or as a kanji of the text, a kanji was each dictionary's entry as it came, with JPDB's words and *漢字分解: 禾 火* as a list of meanings. It's now one entry with the card a word's kanji opens: the meanings by dictionary, the readings once with their share of words, the numbers, the words and notes. Under it, from more than one kanji dictionary, what each says on its own.
- **A kanji's words are those written with it**: *In your deck* and the kanji page's list no longer show a word under a kanji only another spelling of it has (your 大阪 under 坂, by 大坂).

## 4.14.0

- **Hiroi no longer opens when you only wake the phone**: holding the power button a little too long to turn the screen on opened it on the lock screen. It now doesn't open while the phone is locked, nor in the first half second after the screen turns on. **Open on the lock screen**, in the setup screen, lets it open there again, to read the notifications.

## 4.13.0

- **Hiroi can stay open when you switch apps**: with *Keep Hiroi open when you switch apps* on in the setup screen, going to another app, Home or Recents no longer loses the overlay. Go back to the app it was over and it's there again, with the word you were looking at. A frozen screen comes back as it was; a live one is read again. It's off by default, can be on in every app or only in some, and only comes back within the time you set (5 minutes to start with).

## 4.12.0

- **Duplicates in your deck on the home screen**: when the deck your cards go to has a word with more than one note (the same first field, and the same context with a context field), the home screen warns about it, with how many words and the first few. Tap it for the whole list: tap a word to see its notes in Anki, or show all of them. *Hide* hides the warning until another duplicate turns up.

## 4.11.1

- **A grammar dictionary's word is one result with the word**: Bunpro gives ざるを得ない, 余り, 以下 and about 500 more no reading, so its definition was a separate result without furigana, after Jitendex's. It now joins the word read with kana. If the term has several readings, it joins only when they're readings of one word (以下: いか, いげ). It stays on its own when they're different words (上: うえ, かみ, じょう).

## 4.11.0

- **Translations over the screen fit their box**: with 文A, a translation longer than the text it's over gets smaller first, down to half the size of the characters under it (zoom in to read it), in a narrower font, instead of spilling out of its box. One that still doesn't fit grows towards free space instead of over the text next to it.
- **The box's outline goes around its translation**: where a translation still needed more room, the outline follows it, and tapping anywhere on the translation opens the box.

## 4.10.0

- **Read the screen again from the round button**: its first icon reads the app as it shows it now, such as a subtitle or a game's line that has moved on, or a page that has finished loading, without closing Hiroi and opening it again. Triggering Hiroi again keeps the frozen screen, so before you had to close it first. It needs the accessibility service, and isn't there on a saved screen or a picture.

## 4.9.1

- **A word with furigana on an Anki card is one box again**: on Kaishi's back, 聞こえる (its 聞 with furigana) was two boxes, 聞 and こえる, because the word sits in the same element as the card's other lines. Text between an element's blocks is now one box.
- **A sentence with line breaks is one box**: on Game Gengo's cards (and other web pages), a sentence with furigana broken over several lines (`<br>`) came as a box per piece between its furigana. It's one box now, its lines kept.

## 4.9.0

- **The round button's icons are a single row that grows out of it**: tapped, the button becomes the end of one bar of icons, toward where the screen has the most room (left, right, up or down), instead of two rows beside it. Where they wouldn't all fit, the icons get smaller.
- **OCR only is switched with a tap**: its icon switches it on or off at once, for the screen and for the app from then on. Hold it for the menu, to switch the screen and the app apart.
- **Help is no longer among the round button's icons**: it's under *Settings → Help*.
- **The average frequency tag is called Rank**: it's the harmonic mean of the lists' ranks, as before.
- **A word's pitch accent is a purple pill**: in the row of tags it shows just the first pronunciation, without the dictionary's name. Tap it for all of them with their dictionaries and tags, and again to hide them.
- **The long-pressed ＋ Anki dialog is shorter**: its context box is just *Context*, without the field's name, and the line about cutting the sentence shorter is gone.

## 4.8.1

- **Furigana over a picture's text take its colours**: over text OCR read, such as the white subtitle of the Help page's example picture, the readings and the words' brackets are white with a dark outline like the text, instead of dark ink on top of white letters.
- **Thinner brackets and underlines in the overlay**: *Split into words*' brackets are thinner and closer under their word, and the *Underline* mark style is thinner, so they don't run into the line below.

## 4.8.0

- **A warning when another form of the word is already in Anki**: a word with several spellings (いつ・何時, 寿司・鮨) shows a ⚠ before *＋ Anki* when one of its other spellings has a note, so you don't add the word twice. Tap it to see which. With *Group related terms*, a result's other headwords count too.

## 4.7.0

- **An app's long text is a box per paragraph**: an article, a web novel's chapter or a notice that an app shows as one piece of text gets a box for each paragraph instead of one for all of it, so the panel opens on the paragraph you tapped. A paragraph starts after an empty line, at a line indented with a full-width space (as a novel's are), at a line of dialogue in 「」 on its own in a longer text, and at each item of a list (・, ①, 1.). Paragraphs scrolled out of sight are left out. Subtitles and labels broken over two lines stay one box, as does OCR's text. Long-press the boxes to join paragraphs again.

## 4.6.0

- **A word can have a note per sense**: choose a *Context field* under *Anki → Cards* (none by default), such as *MiscInfo*. Long-press *＋ Anki* and type a context above the sentence ("hang", "multiply"): a card with a context the word's notes don't have yet is a note of its own, and isn't a duplicate of the others. The dialog lists the contexts already in Anki for the word. A card with the same context as an existing note is a duplicate of that note, so it's replaced, overwritten or not added as usual.
- **The results say which contexts a word has in Anki**: a tag after its Anki tag, such as *2 contexts*, lists them when tapped. *Open in Anki* opens all of the word's notes, also when they all have a context and *＋ Anki* would add a new one.
- **Choose what happens to a duplicate as you add the card**: when the card would duplicate a note, the long-pressed *＋ Anki* dialog has *Replace*, *Add another* and *Overwrite*. It starts on what a tap would do. *Replace* is greyed out once the note is studied, and *Add another* works even when duplicates aren't added. *Already in Anki* and *✓ Added* can now be long-pressed for this too.

## 4.5.0

- **A duplicate you haven't studied yet can be replaced**: when the note a card would duplicate has only new cards, its button says *Replace* instead of *Already in Anki* or *＋ Anki again*. The card then takes the note's place: each field gets the new value unless that's empty, and the note keeps its deck, tags and cards. If you studied it in the meantime, it isn't replaced. *Anki → Cards → Replace a note not studied yet* turns it off.

## 4.4.0

- **A word's Anki tag says which mark rule it's in**, in the rule's colour: *✓ Mature*, *✓ Learning*, *✓ New*… instead of just *✓ in Anki*. Tap it for the rule's search, and for the spelling of the note it matched when that's the other kana (ゴミ for ごみ).
- **Stats shows each rule's words**: a line per rule with how many different words on screen it marks and its share of the text (*■ Mature  12 words · 20%*), as AnkiMark's popup does.
- **Words you keep looking up are no longer marked by default**: the pink background on words looked up on 3 screens or more is off until you turn it on under *Settings → Marks*. If you've already changed this setting, your choice stays as it is.

## 4.3.0

- **The example picture on the Help page has a tiny line in its corner**, like a credit on a photo, too small for Hiroi to read with the rest of the screen: zoom in and use *Read an area* on it.

## 4.2.0

- **Split into words puts a bracket under each word** (└──┘) instead of underlining them green and purple in turn, which looked like the marks' colours. The brackets are dark ink with a light outline in the overlay and the text's colour in the panel, where they get room of their own under each line instead of covering a mark's underline. A word broken over two lines is open at the break.

## 4.1.0

- **A word's header is shorter**: Anki status, frequency and pronunciation share one row of tags.
- **Average frequencies is on by default**, and the *Average* tag shows each list's tag when tapped (*+3* says how many lists there are). A word in only one list shows that list's tag.
- **One pronunciation shows**, at the end of the row of tags. *+2* after it shows the others, a line per dictionary, and *−* hides them again.
- How often you looked a word up says just *3×* instead of *looked up 3×*.

## 4.0.0

- **The round button opens a row of icons**, without the instructions: Marks, Furigana, Translate the screen, Read an area, All, OCR only, Save (or Compare on a saved screen), Profile, Stats and Help. Hold an icon to see its name. Hold the round button to close Hiroi; dragging it still moves it.
- **Stats** shows what the instructions bar showed, and more: the boxes and where they're from, the characters and how many are marked, how the screen was read, and how long OCR took.
- **OCR only** leaves the app's own text out, so every box is one OCR read on the screen: for this screen, at once, or always in an app.
- **Save can be undone**: Undo in the bar that shows after saving, or a tap on Save again, removes the saved screen.
- **A box's buttons are icons too**: the round button at the left (back to its icons; hold it to close Hiroi), then Correct, Read again, Hide, Translate and Share. Translate translates the box (hold it for other services). Read again and Hide are no longer under the pencil.
- Correcting a box's text happens in the panel: tap in the text to place the cursor, and the tick (or Back) when you're done. There's no Cancel or As read any more; open Hiroi again to start over.
- Gone from the panel: Look up (sending the text to a dictionary app; Share still sends it to apps), Copy (in Share), All (on the round button), ✕ (hold the round button), and the choice of translating the sentence, the box or all boxes.
- **How to use is now Help**, in sections, one line for each thing you can do. Help on the round button opens it at the overlay's sections.

## 3.24.0

- A kanji's card underlines the words its kanji dictionaries list (such as JPDB Kanji's) that are in your Anki deck, in their marks' colour, as "In your deck" does.

## 3.23.0

- Long-pressing ＋ Anki has **Add without a sentence** in place of *Add with just the word*: the card is added right away with no sentence at all, so `{sentence}`, `{sentence-furigana}`, `{cloze-prefix}`, `{cloze-body}`, `{cloze-suffix}` and `{sentence-translation}` are empty, instead of having the word in them.

## 3.22.2

- **Immersion Kit's example sentences have their audio and pictures again.** Immersion Kit renamed the setting that gives a file's whole address, so cards said "couldn't download" for every one of its files, and the source line showed a file's name in place of the kind of show.
- When Immersion Kit or Tatoeba is busy (Immersion Kit allows only about ten searches in a row) or doesn't answer, Hiroi waits a moment and asks again, up to twice, before giving up.
- A card no longer asks again for the examples the panel just showed.
- If an example's audio or picture still can't be downloaded, the card takes the source's next example in its place, or the next source's for {example-sentence}. If none can be had, the card keeps the first example and says why its file is missing.

## 3.22.1

- The How to use page says how to read an area, Read again and Not text, and that a long-pressed box is joined when you lift your finger.

## 3.22.0

- **While a finger slides along the text, the panel is small**: only the word under it, its reading and its first meanings, so it covers less of the page, and keeps up with the finger better. Lift it and the panel shows that word's results in full, with the sentence and its translation.

## 3.21.1

- In text read by OCR, two lines with an empty line between them, such as in a note in GitJournal, are two boxes instead of one with the lines run together, so a word's sentence ends at the empty line.

## 3.21.0

- **Read an area**: hold a finger on the screen and drag over text (or tap the corners icon in the full hint, then drag), and OCR reads just that area, made bigger. It finds small text that reading the whole screen misses (the test manga page shrunk on a phone's screen: 74 of 77 characters in its bubbles instead of 27), and fixes a bubble OCR or mokuro split, missed or misread. What it finds takes the place of the boxes there, outlined in teal.
- **Read again** and **Not text**, in ✎ for the box in the panel: OCR reads the box again on its own, or the box is left out (a window mokuro took for text). **As read** puts back what was there before an area was read. Save keeps all of it with the screen.
- A box is joined onto the one in the panel when you lift the finger after long-pressing it, so a long press can go on into marking an area.

## 3.20.0

- **Slide a finger along the text** to look words up as it goes: put it down on a box and move it, and the word under it is looked up, with a light tick as it reaches the next. Lift it on the one you want; only that one counts as looked up. Easier than aiming a tap at one small character, and a speech bubble reads without lifting the finger.
- **Swipe sideways** over the panel's text or the results to go to the next word (swipe left) or the one before (right), in the panel's text as the dictionaries split it.
- **Pull the panel past the edge** by its bar at the top, down at the bottom or up at the top, and let go to go back to the overview, as a tap outside the boxes does.

## 3.19.1

- In vertical text read by OCR (a manga's speech bubble), the looked-up word and marked words are one band down their column, instead of a box around each character with gaps between them. Their line and underline are left of the column, where split words' are, and furigana are centred beside their word.

## 3.19.0

- **Boxes are outlined, not filled**, so the text in them (a speech bubble) stays as it is. *Boxes* in Settings → Setup chooses how they show: *Filled* as before, *Outline only*, or *Hidden until tapped*, which shows the screen or manga page as it is with only the box you tapped. Hidden boxes show for a moment when the overlay opens (and when OCR finds more), and while you hold a finger outside them; OCR's text is drawn only over the box you tapped.

## 3.18.0

- **LFM2**, a better and slower translation on the phone, in the APK (230 MB of it; `./podman-build-apk.sh --no-lfm2` builds without): Liquid AI's LFM2-350M-ENJP-MT, a small language model made to translate between Japanese and English, added under *Translation* → *Services*. It gets casual speech, slang and names right more often than Firefox's models (食べ過ぎちゃった…お腹いっぱい: "I ate way too much… I'm completely stuffed." where Firefox has "full of stomach"), in a second or two a sentence, so it translates single sentences: the panel's, the Translate page's and cards'; 文A translates the whole screen with the next service. Put it first to use it always, or below Firefox's models and long-press a translation to try it. Other languages go on from English with Firefox's models. It needs a processor from about 2018 on.

## 3.17.2

- A tap on a word in a long text on a web page or an Anki card looks up that word again, not one near the text's start. Chrome doesn't know where some characters are, such as a line break or the space where a line wraps. For those it gives the whole text's box, so a tap anywhere in the text found the first of them. Those characters are now passed over.

## 3.17.1

- On a kanji's card, a word in its *Words* line looks up the whole word when tapped, as those under *In your deck* and *Words with* do: tapping 傷 in 損傷 on 損's card looked up 傷 instead of 損傷. The words are underlined with dots to show they can be tapped.

## 3.17.0

- **Translation on the phone uses Firefox's models** instead of Google's ML Kit: the ones desktop Firefox translates web pages with, which leave out far fewer words (ML Kit made 胸が大きい "Chest", and 彼女は笑いながら「もう知らない！」と言って部屋を出て行った "She went out of the room saying that she laughs"), and are open source. They're downloaded from Mozilla the first time you translate, or with *Download* under *Translation*: about 70 MB for English, about 40 MB more for another language, which is translated through English. ML Kit's models are deleted, and *ML Kit (on this phone)* in your services is *Firefox's models (on this phone)* now.

## 3.16.2

- On the search page, a word's other spellings found by meaning open when tapped: searching *Butterfisch*, the tiles 鯧 and マナガツオ (other spellings of 真魚鰹) opened nothing, as they were hidden as spellings to choose under 真魚鰹's tile. Each tile now opens its own entry, with the word's spellings above it as buttons, its own chosen; another opens that spelling's tile.

## 3.16.1

- A word's other spelling chosen, its **Conjugations** row says which form the text was, as the word's own does: 足がついた has *Past* under 足が付く too, with 足が付いた in bold in its table.

## 3.16.0

- A word's other spellings show with it even where the text is spelled only one way: 足がつく has a **足が付く** button beside it, 寿司 has 鮨 and 鮓, 見る has 観る and 視る, as the dictionary lists them among the word's forms. Before, only the spellings the text itself matched had a button (いつ・何時 for いつ). With *Group related terms* on they were already the result's headwords.

## 3.15.0

- The **✕** beside the round button is gone, so it no longer covers the screen. Close the overlay with Back from the overview (with gesture navigation, a swipe in from either edge of the screen) or the ✕ in the panel.

## 3.14.2

- In mokuro's reader, Hiroi opened right after you turn a page reads the page's own text again, instead of sometimes leaving its lines apart in the wrong places, or out, and OCR reading the picture there: the browser takes a moment to report a page's new text, so Hiroi reads a web page a second time and goes on once two reads are the same.
- In browsers built on Android's WebView, a page shown full screen (mokuro's reader) no longer makes Hiroi wait 3 seconds before it opens.

## 3.14.1

- **＋ Anki waits until Anki has answered** whether the word already has a note, instead of showing first and changing to *Already in Anki* a moment later, so a card can't be added twice by tapping it too soon. Anki is asked as soon as the word is found, while the results are drawn, rather than after the rest of the results and any lookups after it, so the button and the *in Anki* tag show sooner. With AnkiDroid, it's one search per word instead of two.

## 3.14.0

- **Words with it**: every result has a **Words with 勉強 ▸** row under its definitions, which shows the other words that start with the word, end with it or have it inside, the commonest first, as a kanji's card lists the words written with it. Tap one to look it up; **All ›** shows all of a line's words with their definitions.

## 3.13.1

- With a dictionary that lists conjugated forms (Wiktionary's, as wty-ja-en has them), a conjugated word no longer finds every word read the same as the one it's a form of: してる and して find する and not 刷る or 擦る, and する's results no longer have those words' definitions (大辞泉's する【刷る】) among its own.

## 3.13.0

- **Camera**, on the home screen (and the launcher icon's long-press menu): point it at Japanese and take a photo, and it opens in the overlay as a screen does, cropped to what you saw: tap a word to look it up (**Aあ Text**), or have every box translated over the photo (**文A Translate**), whichever you chose last. Pinch to zoom, tap to focus, ⚡ for the flash. Closing the overlay goes back to the camera for the next one. The Translate page has 📷 too.
- **Open a picture** (🖼 on the camera, or the launcher's long-press menu) opens a picture from the phone the same way.
- Photos and pictures zoom in sharper: zoomed in the overlay (pinched or double-tapped), a picture bigger than the screen is drawn from its own pixels (up to twice the screen's) rather than enlarged.
- Photos and pictures opened in Hiroi are **saved under Saved screens** once OCR has read them (if it found text), named Camera or after their file, so you can open them again later. *Save photos and pictures opened in Hiroi* on that page turns it off. Save in the overlay saves one again in its place, with the text you corrected.
- **The screen isn't dimmed** behind the overlay any more, so a page you zoom into (a manga in mokuro's reader) looks as it does without Hiroi. *Dim the screen behind the boxes* (Settings → Setup) brings the dimming back.

## 3.12.0

- A tap outside the boxes no longer closes the overlay, which was easy to do by mistake: it goes back to the overview (or shrinks the full hint to the round button) and stops there. Close the overlay with the **✕** beside the round button, the ✕ in the panel, or Back.
- **Double-tap to zoom**: two taps outside the boxes zoom in on the screen as Hiroi shows it, there; two more zoom back out. Pinching still works as before.

## 3.11.0

- The text OCR read looks more like the text below it, as in Google Lens: the picture behind it shows through, with the text taken out and filled in from around it (a photo, gradient or screentone stays one instead of turning into a flat box), bold text is drawn bold, outlined subtitles keep their outline (white text with a black outline, not black text), text with a soft shadow keeps it, and text photographed at a slant (a sign) is drawn at its slant.
- OCR reads text at a slant better: a row turned by 2.5° to 30° is read turned upright, which finds characters it missed before (捨 on a sign photographed at an angle). Lines in clearly different colours, or turned differently, stay in boxes of their own.
- Marks can be kept off the screen: **Marks** in the overlay has *On the screen*, to mark words in every box, in all but the boxes OCR read (so its text drawn over the picture isn't covered), or only in the box you tap. The box tapped shows its marks either way, and the panel always does.
- The overlay's hint sums up the marks in one short line: how much is marked and how many words, then each rule's name and share after its colour and the words looked up often (42% marked · 30 words ■ Mature 20% ■ Learning 14% ■ New 8% ■ 5 looked up), without each rule's word count, which ran over several lines on a phone.

## 3.10.0

- **See which ～ words have an entry**: where a dictionary writes its word as ～ or ― (和独大辞典, 新和英, 大辞泉, 漢検漢字辞典) and the word filled in there makes a word with an entry of its own, that word is a link: 記帳義務 under 記帳, 気が短い under 気, 複式記帳 for 複式～. Tap it to look up the whole word. Words that are only the headword conjugated (歩いて under 歩く) stay plain bold.

## 3.9.0

- **Translate page**, on the home screen (and the launcher icon's long-press menu): type or paste text and it's translated as you type, Japanese into your language or your language into Japanese, whichever you typed. ⇄ translates the translation back, *Every service's translation* shows each service's side by side, and Copy and Share send it on. Japanese can be read aloud (🔊) and its words looked up with furigana (📖). What you translated is kept under *Recent*.
- **More ways to translate**: select text in any app and pick **Hiroi translate** (for text you're writing, **Replace** puts the translation in its place); share text with Hiroi translate; or pick Hiroi as the phone's translation app. **🖼 Picture**, or a picture shared, opens in the overlay: OCR reads it and every box is translated over it, as 文A does with the screen. Long-press a translation in the overlay for *Open in Translate*.
- **DeepL** translates better: it gets the text around what it translates (a sentence's box, the rest of the screen), which it doesn't count against your characters, and the screen's boxes go to it ten at a time instead of one by one. *Translation* has a choice of how formal it is (です・ます or plain Japanese, Sie or du…) and shows how much of the month's characters your key has used.

## 3.8.0

- **Translate the screen**, as Google Lens does: the **文A** icon beside Furigana (tap the round button for it) translates every box and draws the translation over its text, on its background and in its colour, as big as the text it covers, so the screen reads in your language. It uses the translation services set up, in their order. Tap a box to see its own text and look words up in it; hold a finger outside the boxes to see the screen without translations, and tap **文A** again for the original.

## 3.7.0

- **Correct a box's text**: ✎ in the panel turns its text into a field to fix a character OCR read wrong, or a typo in the text itself. **Done** puts it in the box: the word is looked up again, and the sentence, the translation, Share and Anki cards use the corrected text, while the box on screen shows it, outlined in purple. **As read** puts the box back as it was read. Corrections stay until the screen is read again, and a saved screen keeps them. With all boxes in the panel, the correction is only for translating and sharing that text.

## 3.6.0

- **Fold a result**: tap a result's header (beside its word, or the ▾ after its buttons) to fold it to just that line and get to the next result quickly, in search and in the overlay; tap it again to unfold it. Tapping its word's kanji still opens their cards.

## 3.5.0

- **Cards use a web page's furigana**: where a page wrote readings over its text (`<ruby>`, as Aozora Bunko and NHK News Web Easy do), `{sentence-furigana}` has the page's readings instead of guessed ones.
- **New card markers** `{section-url}` and `{link-url}`: a link to the section of the page the word is in (its heading, such as *江戸時代#沿革* on Wikipedia), and a link to where the page's link the word is in goes. Each has a `-plain` version with just the address.
- `{url}` read off Chrome's address bar has the `www.` that Chrome hides (*www.aozora.gr.jp*, not *aozora.gr.jp*), and `http://` for a page that isn't https.

## 3.4.0

- **Cancel adding a card**: while a card is being made, its button reads "Adding… ✕" (or "Overwriting… ✕"); tap it again and the card isn't added, and the button is back as it was. A card already on its way to Anki when you tap still goes in, and says so.

## 3.3.0

- The results' language tabs show as flags: 🇺🇸 for English, 🇩🇪 for German, 🇯🇵 for Japanese (国語) and so on, instead of EN, DE and 国語. Tabs you named yourself keep their names.
- The overlay's Marks, Furigana, Save, Compare and Profile buttons are icons, so they're no longer cut off on a phone. Hold one to see what it does.

## 3.2.0

- The text OCR read is drawn to look like the text below it: in its colours (white on dark stays white on dark), as big as its characters and as long as its line, and a column's ー, 「」 and … stand on end as they do there. It covers the text it was read from, so to compare the two, hold a finger outside the boxes: the screen shows without OCR's text until you lift it.

## 3.1.0

- **More in the long-press dialog of ＋ Anki**: under the sentence, **More ▾** opens what else you can change for this one card (it stays open next time if you leave it so):
- **Translation**: the sentence's translation, filled in as the dialog opens (and again when you change the sentence), to correct before adding. The card takes it as it is instead of translating again.
- **Hint**: a hint for this card only, for the new card marker `{hint}`. The ✎ comment is the word's and goes on all its cards; the hint is for this sentence, such as "said sarcastically". A field called *Hint* (Lapis's, jp-mining-note's) that was empty gets `{hint}`.
- **Picture**: as the card format has it, the whole screen, the box, the picture the text is on, or none (for a spoiler).
- **Tags**: buttons that add a tag to this card: nsfw, blur, spoiler, grammar, check and name to start with, and **+** for others.
- **Fields** nothing fills, such as Lapis's *MiscInfo*: what you write replaces the field's value. On-or-off fields (*IsSentenceCard*) are checkboxes.
- **Deck**: another deck for this card (off unless you turn it on).

  What More offers is set for each card format in *Anki → Cards*: **Long-press ＋ Anki: … things to change**, and the tag buttons next to the tags. Overwriting a duplicate note keeps its deck and tags.

## 3.0.0

- **Google ML Kit's OCR is gone**, and with it *Setup → OCR*: PaddleOCR reads the pictures. Profiles that had ML Kit chosen use PaddleOCR now, which finds lone characters, knows rarer kanji and reads vertical text far better. Saved screens ML Kit read keep its boxes. The on-device translation and the kanji writing page still use ML Kit.

## 2.11.0

- **Pause videos while Hiroi is open** (in the setup screen, per profile, off by default): the video playing below pauses when the overlay opens and plays on when it closes, so you don't miss what's said while you look words up. Players that pause for other apps' sound do (YouTube, most video apps); muted videos keep playing. Music pauses too, so turn it on in a profile for your video apps.

## 2.10.1

- The first card you open in AnkiDroid (its answer side too) is read from the card's own text again, not left to OCR: 2.9.1's way of looking for the page after the overlay opened didn't work, as Android doesn't let Hiroi read an app while the overlay covers it. Now Hiroi waits for the page before the overlay opens, up to 3 seconds (about one on the emulator), and only when a page isn't readable yet. A page that's still being laid out isn't taken half done any more either: the screen is read until it stops changing.

## 2.10.0

- OCR puts a speech bubble's columns together into one box, read from right to left, and a paragraph's rows into one, instead of a box for each line, so a sentence runs on from one line to the next (a word across them is found, and a card's sentence is the whole bubble). Lines of different sizes (furigana), further apart or not lined up (the next bubble or paragraph, a menu's items) stay apart, and a column OCR found in pieces is one line again.
- In mokuro's reader (reader.mokuro.app), a bubble whose columns are further apart in the scan, as some are, is one box again rather than a box for each line.

## 2.9.1

- A card in AnkiDroid whose page Chrome takes longer still to make readable (the first card you open from a deck, a Jitendex entry's example sentence) no longer stays with OCR's boxes: the overlay opens as before and looks for the page again for a few seconds, and once it's there the boxes are the card's own text, furigana and all. While it looks, the overlay doesn't take touches for a moment now and then.

## 2.9.0

- The kanji page says what share of each level's kanji you have in your deck, in all and by how well you know them: 42 in your deck (53%): ● 30 Mature (38%) ● 8 Learning (10%) ● 4 New (5%).

## 2.8.0

- A kanji's card in the results (tap a kanji in a word, or a kanji result) says where the kanji page has it: its group there (N5 to N1, Jōyō, name kanji, or others in your deck) and how well you know it, as the page colours it (● Mature, ● Learning…).

## 2.7.1

- Japanese Wikipedia's articles (its mobile site) are read from the page, not only by OCR, so their boxes are its text as written: Chrome says the box the whole article is in is off screen once you scroll down, as it's only a screen high and the article runs on past it, and Hiroi left out everything in it. In a web page, what shows of a box off screen is read now. A picture without a description of its own isn't read as its file's name (960px-Fuji_Plain.jpg?utm_source=…, joined to its caption), and a paragraph with footnote marks in it ([2], [注釈 6]) is one box, not one for each piece between its links.

## 2.7.0

- Classical and archaic verbs are found from their forms, as JL finds them: す verbs such as 死す, 宣す or 灰燼に帰す (死せず, 死すれば, 死せよ, 帰した), which only found the modern 死する before, and yodan verbs in る such as おじゃる, 恐る or 漁る read すなどる (おじゃらぬ, おじゃった, 恐らず), which weren't found at all.

## 2.6.0

- Where a dictionary writes its word as ～ or ― to keep things short, the results and cards show the word itself, in bold: 和独大辞典's ～義務 under 記帳 is **記帳**義務, 大辞泉's 「―・べてみる」 under 食べる is 「**食**べてみる」. A tap on it in the results looks up the whole compound (記帳義務, not 義務), for a card of its own. 和独大辞典 and 新和英 (～ is the word) and 大辞泉 and 漢検漢字辞典 (― in examples is the word, or the part before the kana written after it) do it from the start. Any other dictionary can be set to in its Details… (Its word as ～ or ―), or this one turned off. It's left off for those whose ～ means any word, as 実用日本語表現辞典's 「～する義務がある」.

## 2.5.3

- Closing the results while a card is being added no longer loses it. It used to be stopped partway, often before it reached Anki, without a word. Now it's finished, and a short message says how it went (食べる: ✓ Added, or why it couldn't be added). So does looking up another word before it's done. The clipboard, for {clipboard-text}, is read as you tap the button, as Android doesn't give it to Hiroi once the results are closed.

## 2.5.2

- A sentence a web page wrote furigana over is one box again where it wraps after the furigana onto the next line (an AnkiDroid card's example: …という事 / か?), instead of a box for each piece between the furigana, so a word can be looked up across them.
- A card in AnkiDroid whose page Chrome hadn't made readable yet (a Jitendex entry, right after the card changed) is read from the page once it is, instead of with OCR.

## 2.5.1

- After adding a card, what couldn't be filled in (an example source that didn't answer, a template that failed) shows in full in a box with OK, instead of a toast that cut it off after two lines. So does why a card couldn't be added.

## 2.5.0

- Text in pictures is read with PaddleOCR now, on the phone like before. It finds a kanji standing alone (a reel's title 犇, which wasn't read at all), knows rarer kanji (檸檬, 囁く, 齟齬), and reads subtitles on busy backgrounds and vertical text better: a column keeps its small kana and punctuation (待って, 、。), and furigana beside a column aren't boxes of their own. ML Kit, which read them before, can still be chosen under *Setup → OCR*.

## 2.4.2

- Looking up a form of する (しました) no longer offers 擦る, 刷る, 剃る and the other words read する as spellings of する. Dictionaries that give every entry the same number (和独辞典, Wiktionary's, 小学館, Bunpro) made all words with one reading look like one word. Those words are results of their own again, after the words that match more of the text.

## 2.4.1

- The kanji page colours a kanji only by the words with it in your cards' word field. A word's other spellings, which the marks also read from your cards (擒 on a card for 虜), still list the word under their kanji, but no longer colour it or count it as in your deck. It takes effect with the next sync of the marks.

## 2.4.0

- A word's kanji show one at a time: tapping a kanji in the word opens its card in place of the one open, and tapping it again closes it.

## 2.3.0

- Tapping a symbol in a definition says what it means at the bottom of the screen, as hovering over it does in Yomitan: in Jitendex's table of spellings and readings, ◇ (a valid combination), △ (common), ▽ (rare), ✕ (irregular), 古 (archaic reading), 旧 (old kanji), ① and ＊ (the senses a spelling or reading is for), the red brackets (〈ateji〉, 《jukujikun》, 〔… only〕), ∅ and the labels (noun, colloquial). Tapping a word in Japanese still looks it up, except in that table, where the spellings are the word's own.

## 2.2.1

- A note open in an app that keeps its whole text in one field, such as GitJournal, is read as the app's text again instead of with OCR. OCR is still used to find which part of the note is on screen and where, but the words are the app's, so a character OCR misreads (轟く as 購く) is looked up as it's written.

## 2.2.0

- Long-pressing ＋ Anki has **Add with just the word** under the sentence: it adds the card right away with the word alone as its sentence, for a word whose sentence you don't want on the card.

## 2.1.0

- Boxes joined by hand are drawn as one shape where they touch or nearly do, such as the lines of a paragraph or a line OCR cut in two. Boxes further apart, such as speech bubbles, keep their own shapes, with a short dashed line from the edge of one to the next instead of through their text.

## 2.0.0

- **Joining boxes by hand**: long-press a box to join it onto the one in the panel, its text after the panel's, as one text: for a sentence split over speech bubbles, lines or a box OCR cut in two. Long-press more to join them too, in the order you want them read (Hiroi doesn't guess which boxes belong together, or their order in vertical text). The word you looked up is looked up again in the joined text, so its sentence on a card, in the translation and in Share goes on into the boxes joined. They're drawn as the boxes they were, with a dashed line from each to the next, and stay joined until the screen is read again; there's no undo.
- **Dragging over the screen to take the text in a region is gone**: its text came in the order of the boxes from top to bottom and left to right, which is wrong for vertical text and speech bubbles. Join the boxes instead. Dragging with one finger now moves a zoomed-in screen about, as two fingers do.
- **Long-press ＋ Anki to choose the card's sentence**: a dialog shows the sentence with the word in bold, to cut shorter or correct (an OCR mistake), or **Whole text** for the box's whole text; **Add card** makes the card with it, in `{sentence}`, the cloze markers, `{sentence-furigana}` and `{sentence-translation}`. The word itself has to stay as it is. A tap adds the card as before.

## 1.25.0

- **Tatoeba's sentences on the phone**: about 148,000 sentences with an English translation and furigana (the Tanaka Corpus, which the EDRDG keeps up to date from Tatoeba), downloaded once over Wi-Fi (14 MB, 28 MB on the phone) and again once a month; on by default, under *Anki → Cards*. Tatoeba's examples then come right away and offline, in the results and on cards, without asking its website (only a recording is still downloaded); its website is asked only for a word the phone has none of.
- A result's **Examples** has a *Tatoeba: 370 sentences* button for all of them, in groups by the particle right after the word (〜な 25.4%, 〜に 22.7% for 十分), or switched, before it (は〜, が〜, as Akebi groups them), each group's first two shown and *More* for ten more at a time. The word is in bold in the sentences with furigana too.
- The search page shows the words a typed word is the start of first, as tiles: 十 has 十分, 十年… above 十's own results. *Words containing 十分 ›* under the text searches *十分*.
- More wildcards on the search page: `*` anywhere (`*感謝*` has 感謝 in it), `**` for at least one character, `?` for exactly one (`食?る`: 食べる, 食える). In text from another app or the clipboard, `?` stays a question mark.
- New Japanese text on the clipboard is searched when the search page comes to the front, with *Undo*; 📋 beside the search box turns that off.
- A link opens one word: `hiroi://word?term=十分&reading=じゅうぶん` shows just that word's results. New card marker `{word-link}` is that link to the card's word.

## 1.24.0

- Setup has a **Power button** button next to *Digital assistant settings*: it opens the setting for what long-pressing the power button does (on Pixel and other phones with Android's own Settings), so it can open Hiroi instead of the power menu. The hint says where that setting is on Samsung, realme, OPPO and OnePlus.

## 1.23.2

- A web page's sentence with furigana is one box again when the page hasn't yet said where some of its characters are, as when a Jitendex example sentence is on screen for the first time: it came as a box for each piece between its furigana, so a word across two (果物 in もっと果物を…) was cut.

## 1.23.1

- Example sentences (in the results and on cards) all have the word: as it's written, inflected (食べた for 食べる) or in kana as its reading (あった for 有る). Tatoeba and Immersion Kit also send sentences with only some of its characters or parts somewhere in them, so ずに had examples such as 静かに or まずい; those are left out. Tatoeba is asked for the word's characters together, so it sends more that have it.
- The word is in bold in an example also where it's inflected.

## 1.23.0

- *Anki → Cards → Fields…* lists the note type's fields in alphabetical order, so a field is easier to find in a note type with many. Cards still get them in the note type's own order.

## 1.22.0

- A word's **More forms** under its conjugations has every form Akebi's conjugator shows that it didn't, and a few more: てよかった, てすみません, ちまう, てはならない, てもかまわない, はしない, がち, 方, に行く, に来る, やがる, まして, ましたら, たらどう, たことがある, なければいけない, の and こと, と, なら, から, そうだ, みたい, らしい, ことがある, が早いか, ともなく, 食べな and ばよかった, each with what it's for.
- The more forms are folded by what they're made from (て-form, ます-stem, た-form, negative, dictionary form, commands, other), each group with how many it has and its first endings, and open on a tap. The group with the form looked up opens by itself. The table above stays as it was, with only the main forms.

## 1.21.0

- Setup says whether the phone may stop Hiroi in the background, and **Run in the background** asks Android to let it. Many phones (realme, OPPO, OnePlus, Xiaomi, Samsung…) stop apps to save battery, and Android then switches Hiroi's accessibility service off. The accessibility button or shortcut then only turns it back on ("Hiroi on"), and it takes another press. The home screen warns about it while the phone may stop Hiroi, and Setup says so when the service was on and has been switched off. Setup also says what to change on realme, OPPO and OnePlus, whose own switches Hiroi can't read.

## 1.20.2

- Words in text that an app fills with invisible characters can be looked up again: Spotify puts one between every two characters, so tapping お in お気に入り found only お. Hiroi leaves them out of the boxes, and out of what's searched on the search page.

## 1.20.1

- In the overlay, tapping Sentence, Panel or All above the translation translates that text, as it was meant to. Before, it only did with automatic translation on.

## 1.20.0

- Exporting (saved screens, the dictionary collection, settings, the marks' settings) asks whether to save it to a file or send it to an app: sending opens the share sheet, where file managers such as Solid Explorer or MiXplorer, Drive or a chat take the file. Android's own Save dialog can't show other apps.
- Importing a file opens the picker that also lists other apps, so it can come from a file manager or any app that hands out files, not only from the phone's storage and Drive.

## 1.19.1

- Adding a card for a word with no example sentences no longer warns about it: the example fields are just left empty. A source that fails (doesn't answer) still says so.

## 1.19.0

- Pinching the overlay with two fingers zooms in on the screen Hiroi shows, boxes and all, and two fingers move it about while it's zoomed in; tap words in it as usual. Before, a pinch was taken for a two-finger drag: it scrolled the app below and the screen was captured and read again. Now the app isn't touched and nothing is read again.

## 1.18.0

- In the Kanji **List**, each kanji's words take one line at most, with how many of your words have it beside them: a tap on the number shows them all (and the common words after them), another puts them back on one line.

## 1.17.0

- Typing in a field with Japanese in it, Hiroi opens right on that field, with the word the cursor is in looked up (the character after the cursor, or before it at the end of what you typed), as it already did with text selected in the app.
- With only the assistant (the accessibility service off), text selected in the app, or a field's cursor, opens Hiroi on it too.

## 1.16.0

- **Kanji** on the main screen, in place of *Write a kanji*, has three tabs:
- **JLPT**: the kanji by JLPT level, N5 to N1, then the rest of the Jōyō kanji, the name kanji and the other kanji of your words in Anki. Each is coloured as the marks colour your words (Mature, Learning, New…), by the best known of your words with it, with how many there are, and each level says how many of its kanji are yours. **List** shows each kanji with your words and then common words written with it. A tap on a kanji opens its card, on a word looks it up.
- **Radicals**: finds kanji by their parts, as Akebi does: tap radicals, and the kanji with all of them show, while the radicals none of them have are dimmed. Find a radical by typing its meaning, its Japanese name or a name of your own (long-press it to give it one).
- **Write**: a kanji written by hand, as *Write a kanji* was; the launcher's *Write kanji* opens it.
- A kanji's card, in the results too, has an **In your deck** line: your words with it, in their marks' colours; a tap looks one up.

## 1.15.0

- A link can open the search page: `hiroi://search?q=食べる` searches 食べる, from an Anki card in AnkiDroid (a link to the card's word, `hiroi://search?q={{text:Expression}}`) or a web page.

## 1.14.0

- A word can have a comment: ✎ beside a result's buttons writes one, and it shows under the word, in a box, every time you look the word up (in the overlay and on the search page), until you change or empty it (tap it or ✎ again). New card marker `{comment}` puts it in a field; a field named like *Comment* or *Notes* gets it suggested. Comments are per word and reading, the same in every profile.

## 1.13.0

- Example sentences show by themselves under a word's definitions once it's on screen, in place of the **Examples ▸** row: Immersion Kit's first one, with a thumbnail of its scene beside it (tap it to see it whole), and the others behind **More examples**. Without an Immersion Kit example, they're all behind **Examples (n)**.
- A word without example sentences shows nothing, and a source that has none or can't be reached no longer says so.

## 1.12.0

- The overlay shows furigana over the kanji of the text on screen, and the panel over its text: by default over the words you don't have in Anki (over all of them without Anki). **Furigana** in the overlay's full hint switches between that, *Over all words* and *Off*, per profile.
- **Split into words** (in the same menu) underlines each word of the screen's text and the panel's on its own, green and purple in turn, so where words start and end shows.

## 1.11.1

- Furigana on a web page, such as those of Jitendex's *See also* links on an Anki card, are no longer read as text of their own (dashed boxes of あな over 穴), and neither are furigana in pictures; a tap there looks up the word under them. A list's ○ is no longer read as る.
- With only the assistant (the accessibility service off), the text of a scrolled web page, such as a long Anki card, is where it's shown again, not off the top of the screen, so the page is no longer read as one big image.

## 1.11.0

- Writing a kanji by hand has a page of its own, *Write a kanji* on the main screen and in the launcher icon's long-press menu, in place of ✎ on the search page. Tapping one of the kanji it may be opens its entry in the kanji dictionaries right away, without the words written with it. Only kanji, radicals and strokes are offered, no kana, letters or words; kana that look like a radical (ロ, ハ, ノ) are offered as it (口, 八, 丿). The strokes stay after a tap, so another can be tried.

## 1.10.0

- Verbs and adjectives have a **Conjugations ▸** row under their definitions, as Akebi has: opening it shows their forms (past, て-form, potential, passive, causative, ば and たら…), affirmative and negative, with the polite ones under the plain ones, and the form that was looked up in bold. It knows the irregular ones (する, 来る, 行く, ある, くださる, 愛する, いい…). する nouns (勉強) show 勉強する's forms, な-adjectives (静か) 静かだ's, and a word that's both (心配) has both.
  - The row says which form was looked up (*godan verb · Past, negative*; 壊れちゃった: *Completed (てしまう) + -た*), and opens at it.
  - Tap a form's name for what it's for (Potential: "can", with an example).
  - Verbs have their honorific and humble forms: their own words where they have them (食べる: 召し上がる, いただく; 行く: いらっしゃる, 参る), else 〜なさる and 〜いたす, or the regular お〜になる and お〜する, marked *(guessed)*.
- **More forms ▸** under the table has those made with them, under what they're made from (て-form, ます-stem, た-form, negative, dictionary form, commands): ている, てある (transitive verbs), てしまう (ちゃう), ておく (とく), てみる, てあげる, てくれる, てもらう, ていく, てくる, てもいい, てはいけない, なければならない (なきゃ), ずに, ず and ぬ, ん, ながら, たり, たばかり, たほうがいい, ことができる, ことにする, 前に, べき, なさい, 食べよ, ら抜き… It's open when the form looked up is one of them.
  - A verb with an intransitive or transitive partner says so above the table (開ける: *Transitive · intransitive: 開く (guessed)*); tap the partner to look it up.
- New card marker `{conjugations}`: that table in a field, the form looked up in bold, with the partner verb and the forms' descriptions as tooltips. *Anki → Cards → Conjugations on cards* chooses its rows; by default the forms where the word changes (present, past, て-form, volitional, potential; adjectives' adverb), a verb's own honorific and humble words and its pair. A field named like *Conjugations* gets it suggested.

## 1.9.0

- A definition can be marked for the card: tap its number in the results, or the number of one sense in it (Jitendex's ①, ②…, which are all one definition), and new card markers `{marked-glossary}` (and `-brief`, `-no-dictionary`, `-plain`, `-plain-no-dictionary`) put only what's marked in a field, as `{glossary}` would show it, so a note type can show it first. Tap again to unmark. A field named like Lapis's *SelectionText* gets it suggested.

## 1.8.1

- Immersion Kit's example sentences put just the word in bold: 仕留め損なった》 had 損なった》 in bold, with the closing bracket.
- Tatoeba's example sentences with a recording come first more often: a recording Tatoeba won't send no longer counts as one, and a sentence with a recording but no English translation now comes before one without a recording. A word whose recordings Tatoeba all keeps to itself (損なう) still has none.

## 1.8.0

- Each result has an **Examples ▸** row: opening it shows an example sentence from each example source (Tatoeba, Immersion Kit) with its furigana, translation and 🔊 for its recording, and **More** shows the next one. Words in them can be tapped to look them up.
- New card markers `{tatoeba-sentences}`, `{immersion-kit-sentences}` and `{example-sentences}` put several example sentences in one field, each with its picture, furigana, audio, translation and source: 2 of each source by default, 1 to 5 under *Anki → Cards*. The one-sentence markers are as before.

## 1.7.0

- Kanji cards have a **Strokes ▸** row under their parts: it draws the kanji's strokes one after another, with their numbers, and shows the tree of what it's built from, as Akebi does (働: 亻 and 動, 動: 重 and 力…). Tap a part in the tree to see its strokes, again for its own card. The strokes come from KanjiVG.
- New card markers: `{kanji-strokes}` draws each kanji of the word stroke by stroke, numbered, and `{kanji-tree}` its tree of parts. Both are in the card's text colour, so they suit dark themes too.
- New card markers `{screenshot-box}` and `{screenshot-picture-box}`: where the box or region the text is from is in the screenshot and in the picture the text is on, as CSS in percent, for a note type to outline it on `{screenshot}` or `{screenshot-picture}`.

## 1.6.0

- A long result shows the first 70 lines of its definitions, then *Show more* for the rest, so the next result is a short scroll away. *Results → Long results* sets how many lines (10 to 200) or turns it off.
- Tabs without results for a lookup aren't shown, instead of greyed out.
- The search page lists your recent searches while nothing is typed, the latest first, each with the word it found; tap one to search it again. ✕ removes one, *Clear all* all of them. A search is kept once its results have shown a moment, or right away with the keyboard's search key, and typing on keeps the longer search instead of each step.

## 1.5.0

- The search page can take kanji written by hand: **✎** next to the search box opens a box to write in with a finger, in place of the keyboard. The characters it may be show above it after each stroke, in any stroke order, and tapping one adds it to the search. Its model is downloaded from Google the first time (ML Kit, on the phone).
- The home screen puts what you use Hiroi for first: **Search dictionaries**, **Lookups** and **Saved screens**, as large cards. Everything else (setup, dictionaries, profiles, results, audio, translation, Anki, marks, sharing, backup, *How to use*, *What's new*, *About*) is under **Settings**, whose line says when dictionaries have updates. After an update, *What's new* is on the home screen until it's opened, and while the accessibility service is off, so are the setup steps.
- A word found by its meaning on the search page (`dach`, `eat`) shows the definitions the meaning is in, and under them **Full entry**, which unfolds the word's other definitions, from the other dictionaries too, as looking up the word shows them: `dach` finds 屋根 by JMdict German's *Dach*, and Full entry adds *Hausdach* and JMdict's *roof*. Before, only the definitions with the meaning were there. A card made from it gets the whole entry.
- A word's kanji open from its headword: tapping 勉 in 勉強 shows 勉's card under the word's tags, and tapping it again hides it, each kanji on its own. The **Kanji** tag that opened all of them at once is gone. The kanji that have a card are underlined.

## 1.4.0

- Text selected in the app opens the overlay on its box, with the word the selection starts with looked up, as a tap on it would. Android reports selections in text fields and in apps' own selectable text; Chrome and WebViews don't report one in a page's text, only in its fields.
- A word a web page wrote furigana over is read as the page says: tapping 昨日 under さくじつ shows さくじつ first, before きのう. Chrome and WebViews say what each furigana reads.

## 1.3.1

- Text a window covers is left out: under a popup or a floating window (a selection toolbar, another app's bubble, Android's accessibility button) or the status bar, the app's text has no box, or a smaller one for the part still showing, so a tap there no longer finds the text hidden under it. Characters whose middle is covered can't be tapped.
- A web page's paragraph with a link in it is one box, as a paragraph with furigana already was: Chrome cut 漢字を読む練習。, with 読む a link, into 漢字, を, 読む and 練習。, so a lookup or a card's sentence had only the piece tapped.

## 1.3.0

- A word's **Kanji** tag shows what the kanji dictionaries say of each kanji as one: the on and kun readings once, with how often each is read so in words where a dictionary says (JPDB Kanji: *On ソン 68%*), the readings only words have (*Also in words ぞん 1%*), the numbers once, and the words written with the kanji. JPDB Kanji's readings were shown as kun readings and its words as meanings. **Results → Kanji** shows each kanji dictionary on its own instead, as before.
- `{kanji-glossary}` marks what each item is (a meaning, a reading with its kind and share of words, a number, a word, a note), for a note type's script to combine the kanji dictionaries or lay them out its own way. It still has each dictionary on its own and looks as before, with the frequency lists' ranks once instead of with each dictionary. `{kanji-meanings}` leaves out JPDB Kanji's words.

## 1.2.3

- Adding a card is faster: the word audio and the screenshot are made at the same time, while the fields are filled, and audio you already played or put on a card isn't downloaded again. In a test, a card whose audio was played took about 0.85 seconds and now takes about 0.4; with audio that still has to be downloaded, making the screenshot no longer adds 0.2–0.3 seconds.

## 1.2.2

- `{popup-selection-text}` is empty unless you selected text in the panel yourself. It was the looked-up word, which the panel selects after a lookup, so note types that show the selection in place of the definitions, like Lapis, showed only the word on the card. To see the glossary on cards made before, clear their selection field (SelectionText in Lapis).

## 1.2.1

- Opening a card in AnkiDroid makes the card's deck AnkiDroid's current deck first, so the card browser shows the card instead of an empty deck. AnkiDroid's browser keeps the deck it showed last until AnkiDroid restarts or a deck is chosen in its deck list; until then, choose the deck or *All decks* in the browser.

## 1.2.0

- **Results → Lookups** has Yomitan's text scan length, how many characters from the tapped one a lookup reads, and its maximum number of results. They're now Yomitan's defaults, 16 characters and 32 results, instead of 20 and 20: raise the scan length to find words longer than 16 characters.
- **Results → Sentence parsing** has Yomitan's options for cutting out a word's sentence: how far around it to look, whether sentences end at the termination characters and line breaks, one of them or neither, and the termination characters themselves, each on or off and part of the sentence before or after it, with quote pairs. They apply to Anki's `{sentence}`, Share's *Sentence* and its translation.
- **Collapse definitions** in a dictionary's settings, as Yomitan's collapsible definitions: its definitions longer than three lines show those, with a button for the rest.

## 1.1.0

- Dictionaries have a kind: words, names, grammar or encyclopedia, read from the title, the description or name tags like JMnedict's; **⋮ → Kind…** on a dictionary sets it by hand.
- Names go in a tab of their own, 名前, grammar in 文法 and encyclopedias in 百科.
- Names and encyclopedias show only for text no word matches as much of: 春 shows the word, not the name Haru, but 田中 is a name if no dictionary has a word 田中. Set such a dictionary to *Words* to have all its entries again.

## 1.0.0

The first version with a number. It reads the text on the screen and looks it up in Yomitan dictionaries, with:

### Reading the screen
- A box over each piece of Japanese text on screen, read through the accessibility service, or as the digital assistant (long-press power); tap a word to look it up, drag over a region to take its text, or drag with two fingers to scroll the app below.
- Taps on words in web pages (Chrome, WebViews), and OCR (ML Kit, on the phone) for text in pictures, games and videos; a speech bubble's lines as one box in mokuro's manga reader.
- The screen kept still while the overlay is open; an open keyboard hidden while the screen is read and brought back after.
- Text that's only for screen readers left out, as are the status bar's and the accessibility button's.
- The round button in a corner with how much of the screen is marked; it and the panel can be dragged out of the way, kept per app.
- Saved screens, to replay, export and import.

### Dictionaries and lookups
- Yomitan dictionary zips: terms, frequencies, pitch accents, IPA and kanji, in Hiroi's own compact file format; their order, switches, updates (with a weekly check) and collections.
- Results as Yomitan shows them: deinflection, grouping, frequencies, pitch accents, tags, images and tables, a tab per language, other spellings of a word as one result, and lookups in definitions; your own text size and CSS.
- A search page with romaji, wildcards, search by meaning and furigana, also as *Hiroi search* in other apps' text selection menu.
- Word audio from several sources, including a local audio database, and translation on the phone, by DeepL, LibreTranslate or an app.

### Anki
- Cards through AnkiDroid or AnkiConnect, filled by Yomitan's note builder and Handlebars templates, with duplicate checks, screenshots, example sentences and where the text is from.
- Words you have in Anki marked on screen by rules of your own.

### Settings
- Profiles, each with its own settings and dictionaries, for the apps you pick; settings export and import.
- Share targets, lookup counts by day, and an About page with the commit the app was built from.
