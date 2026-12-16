# Hiroi 拾い

A small Android app that picks up the text on your screen, even in apps that don't let you select it, so you can copy it or send it to a dictionary app such as PopLingo or Takoboto.

It reads text through an **accessibility service**, which sees every window, including the status bar, notifications and dialogs. It draws a box over each piece of text that contains Japanese. Tap a word in a box to look it up in your own **Yomitan dictionaries**, the same zip files desktop Yomitan uses. This works in web pages too (Chrome, apps' WebViews). If the app doesn't report where its characters are (games, some custom views), the tap opens the box's text in a panel, and you tap the word there. Conjugated forms are found too: 食べさせられなかった → 食べる. Long-press other boxes to join them onto the one you tapped, for a sentence split over speech bubbles or lines. The panel translates the sentence you're reading, and **Share** sends the word, its sentence, the box or your selection to the clipboard, any app, DeepL, ChatGPT and so on.

| The overlay | A lookup | Sharing | In a web page | Search |
|---|---|---|---|---|
| ![Boxes over the text on screen, words from Anki marked by rule, a picture read with OCR](docs/screenshots/overlay.png) | ![The panel with the tapped sentence, its translation and the results for 勉強](docs/screenshots/lookup.png) | ![Two sentences in the panel; the Share menu with Word, Sentence and the panel's text, Copy, Share…, DeepL and ChatGPT](docs/screenshots/share.png) | ![Japanese Wikipedia in a browser: 日本語 tapped on the page, one result with both readings, にほんご・にっぽんご](docs/screenshots/web.png) | ![The search page: tabesaserareta typed in romaji finds 食べる](docs/screenshots/search.png) |

The screenshots are from the emulator (`scripts/emulator.sh`), on Hiroi's example sentences with the example dictionary and a small Anki deck:
- **The overlay:** every piece of Japanese text gets a box. Words you have in Anki are marked in their rule's colour (mature, learning, new), and the round button in a corner shows how much of the screen's text that is, with the number of boxes under it and a ring in the rules' colours (tap it for its icons). The sentence in the picture at the bottom is read with OCR (the dashed box).
- **A lookup:** tapping 勉強 shows its reading, Anki status and the dictionary's definitions; under the sentence, its translation (by Firefox's translation models, on the phone).
- **Sharing:** after tapping 届かなかった, **Share** offers the word, its sentence or all of the panel's text, for the clipboard, any app, DeepL or ChatGPT. (This screenshot is from before dragged regions were taken out: the panel's text is now a box, boxes joined by long-pressing, or all.)
- **In a web page:** tapping 日本語 on Japanese Wikipedia (text CC BY-SA 4.0) looks it up right away. With *Group related terms*, both readings are one result, にほんご・にっぽんご, and each definition says which reading it's for.
- **Search:** typing `tabesaserareta` searches たべさせられた and finds 食べる; **文A Translate** translates the searched text.

## Ways to open it

| Trigger | How |
|---|---|
| **Long-press the power button** | Make Hiroi the *digital assistant app*, then set the power button to open the voice assistant. On many phones this is under Settings → Additional settings → Power button. Gesture navigation can also open the assistant by swiping up from a bottom corner. |
| **Accessibility button / shortcut** | Once the service is on, Android shows the accessibility button: a floating button with gesture navigation, a nav-bar icon with buttons. You can also set the shortcut to *hold both volume keys*. |
| **Camera, or a picture** | **Camera** on the home screen (or the launcher icon's long-press menu) reads text through the camera, and **Open a picture** a picture from the phone, in the same overlay: see [Camera and pictures](#camera-and-pictures). |

With the keyboard open, Hiroi hides it before it reads the screen. Opening the overlay would close the keyboard anyway, and the app below would then move its text to where the keyboard was, away from the boxes. So Hiroi reads the screen once the app has moved its text, and opens the keyboard again on the same field when the overlay closes.

The screen stays as it was at that moment while the overlay is open: Hiroi shows the screenshot it took then behind the boxes, so a notification or toast that closes itself, a video or an animation doesn't take its text away (only the status and navigation bars stay live). Triggering Hiroi again with the overlay open keeps that moment. It can be turned off in the setup screen; apps that forbid screenshots stay live either way.

The screen shows as it is behind the boxes, not dimmed, so a page zoomed into (a manga in mokuro's reader) looks as it does without Hiroi. **Dim the screen behind the boxes**, in the setup screen, darkens it a little so the boxes stand out; OCR's text and translations drawn over the picture are darkened with it, so they still match it.

The boxes are outlined, so the text in them shows as it is. **Boxes**, in the setup screen (and per [profile](#profiles)), chooses how they show: *Outline only*, *Filled* (tinted blue as well), or *Hidden until tapped*, for reading a manga page as it is: only the box you tapped shows, the others for a moment when the overlay opens or OCR finds more, and while you hold a finger outside them. OCR's text, drawn over the picture where it read it, is then only drawn over the box you tapped; translations (文A) show over every box either way.

**Pause videos while Hiroi is open**, in the setup screen, pauses the video playing below when the overlay opens and plays it on when the overlay closes, so you don't miss what's said while you look words up. Hiroi takes the phone's audio for the moment it's open (audio focus, as a voice assistant does), and players pause for that: YouTube, and the many players built on ExoPlayer. A muted video (Instagram's reels until you turn the sound on) has no sound to give up and keeps playing, and so do the few players that ignore other apps' sound. It's off by default, and per [profile](#profiles): music would pause too, so turn it on in a profile for your video apps.

When the accessibility service is off, the assistant trigger still works. It then uses the view tree the system gives assistant apps, which covers only the foreground app and has less accurate positions.

Views without text can still have a description, which is what a screen reader such as TalkBack says for them. Some apps draw text that way (Instagram's 表示を増やす), so Hiroi takes descriptions as text, except where they're clearly only for screen readers:
- an image's (the back arrow);
- a small, square button's (Instagram's heart, いいね！);
- one that would have to be drawn huge to fill its view (Instagram's リール動画です。ダブルタップで再生… over the whole reel);
- any in the status bar (電波状態:レベル3).

Other text only for screen readers, such as Instagram's 「いいね！」の数は1621件です under the 1,621 it shows, goes once OCR has read the screen ([OCR](#ocr)).

## The app

Hiroi's home screen leads to what you use it for: **Search dictionaries** ([Search](#search)), **Translate** ([Translate page](#translate-page)), **Lookups**, the words you looked up and the cards you added ([Lookups](#lookups)), and **Saved screens** ([Saved screens](#saved-screens)). Everything else is under **Settings**: setup, dictionaries, profiles, results, audio, translation, Anki, marks, sharing, the settings backup, *Help*, *What's new* and *About*. Until the accessibility service is on, the home screen also has the setup steps below.

## Setup on the phone

1. Install the APK.
2. Open Hiroi → *Accessibility settings* → turn on **Hiroi screen text**.
   On Android 13+ a sideloaded app's switch is greyed out at first. Open *App info*, tap ⋮ and choose **Allow restricted settings**, then try again.
   Many phones (realme, OPPO, OnePlus, Xiaomi, Samsung, Huawei…) stop apps in the background to save battery, and Android then switches the stopped app's accessibility service off. The accessibility button or shortcut then doesn't open Hiroi: it only turns the service back on ("Hiroi on"), and it takes another press. Setup says whether Hiroi may run in the background, and **Run in the background** asks Android to let it. On realme, OPPO and OnePlus, also turn on *App info → Battery usage → Allow background activity*, and lock Hiroi in the recent apps (long-press its card). Those phones' own switches can't be read, only Android's. The home screen says so while the phone may stop Hiroi, and Setup says so when the service was on and has been switched off.
3. Optional: *Digital assistant settings* → choose Hiroi, and enable *Use text from screen*. If long-pressing power still opens the power menu, *Power button* (next to it) opens the setting for what it does, or the phone's Settings where Android has none: set it to the digital assistant.
4. Optional: import a Yomitan dictionary zip under *Dictionaries*.
5. Trigger it on any screen and tap a box. If you had text selected in the app, or were typing Japanese in a field, it opens right on that box instead, with the word the selection starts with, or the word the cursor is in, looked up (the character after the cursor, or before it at the end of what you typed). Then:
   - tap a word to look it up in your dictionaries. The matched word gets selected, and **Share** offers it, its sentence or the box ([Sharing](#sharing));
   - or slide a finger along the text: put it down on a box and move it, and the word under it is looked up as it goes, with a light tick at each new word, the panel showing only the word, its reading and its first meanings while the finger moves, so it covers less of the page, and the word's results in full once it's lifted. That's easier than aiming a tap at one small character, and a speech bubble or a line reads without lifting the finger; over the gap to the next box (a line's, a speech bubble's), the one it was over stays. Lift it on the word you want: only that one counts as looked up ([Lookups](#lookups)), not those it passed. Held still a moment before it moves, it marks an area for OCR to read instead (**Read an area**, below). While the screen is zoomed in, one finger moves it about instead;
   - swipe sideways over the panel's text or the results to go to the next word (swipe left) or the one before (right): the words as the dictionaries split the text, as for its furigana, so punctuation is skipped. At the first or last word, the phone buzzes once and the word stays. Not over the results' tabs while they scroll sideways;
   - or long-press to select text yourself, for **Share**, or to pick a dictionary app in the selection menu.
   - long-press another box and lift your finger to join it onto the one in the panel: its text goes after the panel's, as one text, and the word you looked up is looked up again in it, so its sentence (on a card, in the translation, in Share) goes on into the box joined. Long-press more boxes to join them too, in the order you want them read: beyond a speech bubble's or paragraph's own lines, which are one box already ([OCR](#ocr)), Hiroi doesn't guess which boxes belong together or in what order, you say so. Joined boxes are drawn as one shape where they touch or nearly do (the lines of a paragraph, a line OCR cut in two); boxes further apart (speech bubbles) keep their own shapes, with a short dashed line from the edge of each to the next, in the order you joined them. Either way they're tapped as one, and the words in them are marked and get furigana as one text, so a word cut at a box's edge is found. They stay joined until the screen is read again (a new trigger, or a scroll); there's no undo. Long-pressing a box with no box in the panel just opens it.
   - ✎ (in the box's row of icons) corrects the panel's text, where OCR read a character wrong or the text itself has a typo: the text becomes a field with the keyboard up, where a tap places the cursor instead of looking a word up, the panel moves to the top above it, and the pencil becomes a tick, which puts the corrected text in the box, as Back and the round button do. The word you looked up is looked up again where it is in the corrected text, and everything that uses the panel's text uses the corrected one: lookups, the sentence on a card (`{sentence}`, `{sentence-furigana}`), the translation and Share. The box on screen shows the corrected text (over OCR's, in its colours and size) and is outlined in purple. What Hiroi knew about the characters goes with them: a character typed in place of others is where they were on screen, so tapping it and its highlight work, and the page's links and furigana stay over the characters they were over, furigana only where those are left as they were. There's no cancelling: open Hiroi again for the box as it was read. A box joined to others is corrected as one, each box getting its part of the text, and a box whose text is all deleted leaves the joined one and is shown on its own again. Corrections stay until the screen is read again, like joined boxes; Save keeps them with the screen ([Saved screens](#saved-screens)). With **All** (on the round button) in the panel, the correction is only for translating and sharing that text; the boxes stay as they are.
   - Where OCR read a box wrong, missed text or took something for text, fix the boxes by hand:
     - **Read an area**: hold a finger on the screen and drag (or tap the round button, then its corners icon, and drag) over the text. OCR reads that area on its own, made bigger, which finds small text that reading the whole screen at once misses: the detector looks for text on the whole screen shrunk to 960 pixels long. The boxes it finds there take the place of those whose middle is in the area (the app's, OCR's, mokuro's), are outlined in teal, and the first opens in the panel. Zoomed in, the area is marked where it shows. For a photo or picture, OCR reads its bigger copy.
     - In the box's row, **Read again** (the arrow going round) does that for the box in the panel, and **Hide** (the eye struck through) leaves the box out, such as a window mokuro took for text.
     - These stay until the screen is read again, like joined and corrected boxes, and Save keeps them with the screen: replayed, the areas' boxes are there as they were read, and the boxes left out are left out again (OCR's, where it finds one in their place, even read differently).
   - Drag with two fingers to scroll the app below, as you would with one finger without the overlay: the screen follows your fingers, then the overlay gets out of the way while Hiroi does the drag on the app, and comes back with the boxes for what the app shows then. Lift your fingers moving and the app flings on, stop before lifting and it stops there. The overlay is back about a second after you lift them (Android allows one screenshot a second), once the app has stopped moving, and OCR then reads the new screen. This needs the accessibility service, which Android then lists as able to perform gestures; it doesn't work with just the assistant trigger or on a saved screen.
   - Pinch with two fingers to zoom in on the screen as Hiroi shows it, with its boxes, to read small text or tap a word in it, or double-tap outside the boxes to zoom in there; while it's zoomed in, one finger or two move it about, and pinching back out or another double tap puts it as it was. It's Hiroi's own screenshot that's zoomed, so the app below isn't touched and nothing is read again. With *Freeze the screen while Hiroi is open* off, or in an app that forbids screenshots, the screen is live and there's nothing to zoom.
   - A box's row of icons, under its text: the round button at the left, then ✎ (correct the text), **Read again**, **Hide**, **文A** (translate the box, [Translation](#translation)) and **Share**. Hold an icon to see its name.
   - The round button at the left of the box's row, Android's Back, a tap outside the boxes, or pulling the panel by its bar past the bottom of the screen (or past the top, where it's at the top) and letting go there goes back to the overview: the round button with how much of the screen is marked and how many boxes there are. Holding the round button, in the corner or in the box's row, or Back from the overview (with gesture navigation, a swipe in from either edge of the screen) closes the overlay; a tap outside the boxes never does, so it isn't closed by mistake.
   - Tap the round button for its icons, beside it: **Marks** ([Marking the words you have](#marking-the-words-you-have)) and **Furigana** ([Furigana and words on screen](#furigana-and-words-on-screen)), **文A** (translate the screen, [Translation](#translation)), **Read an area**, **All** (every box's text in the panel), **OCR only**, **Save** ([Saved screens](#saved-screens); **Compare** on a saved screen), **Profile** ([Profiles](#profiles)), **Stats** and **Help**. Hold an icon to see its name; tap the round button again or outside the boxes to close them.
     - **Stats** shows, in the panel: the boxes and where they're from (the app, OCR, areas read), the Japanese characters in them and how much of that is marked, with each rule's words and share, how the screen was read and how long OCR took, a saved screen's date, the profile and the boxes hidden.
     - **OCR only** leaves the app's own text out, so every box is one OCR read on the screen: for apps whose text is in the wrong place, or isn't what the screen shows. *Read this screen with OCR only* switches at once, without reading the screen again; *Always OCR only in* the app keeps it so for that app's screens. The round button then wears a small OCR tag.
     - **Help** opens Hiroi's Help page at the overlay's sections.
   - If the round button or the panel covers something, drag it away: the button by itself (it goes to the nearest edge), the panel by the bar at its top (to the top or bottom, or anywhere between). Hiroi keeps the place for the app the overlay is over. Where the panel would cover the box you tapped, it moves to the top or bottom for that one, away from it. Long-press the panel's bar to put it back where it hides the least.

## Example

The app's *Help* page has Japanese example sentences to try Hiroi on, and a button that imports a small example dictionary with every word in them (`app/src/main/assets/example-dictionary.zip`). Its definitions are entries from [Jitendex](https://jitendex.org) (CC BY-SA 4.0, by Stephen Kraus, based on JMdict by the Electronic Dictionaries Research Group and Tatoeba example sentences). `scripts/make-example-dictionary.py <jitendex-yomitan.zip>` rebuilds it. The last example is a picture: a sentence in front of a photo-like sunset, as people post them, to try OCR on. A second sentence in its bottom right corner is tiny (5 sp), like a credit on a photo, too small for OCR of the whole screen: it's for zooming in with Android's magnification and reading just that area.

## Dictionaries

Import Yomitan dictionary zips under *Dictionaries* in the app, or open a downloaded zip with Hiroi (*Open with* / *Share*): term dictionaries (Jitendex, JMdict), frequency lists (JPDB), pitch accent (Kanjium) and kanji dictionaries (KANJIDIC). Each is stored in a file of its own on the phone, in Hiroi's own compact format: Jitendex takes about 74 MB instead of the 540 MB of JSON in its zip, and lookups search the files where they are, without loading them. Their list, with their order and switches, is a small JSON file. Importing reads a dictionary's files as they come, so big ones (大辞泉, Wikipedia, a million frequency rows) fit in a phone's memory too. So are the images some dictionaries come with: pictures, diagrams or stroke orders that definitions show. Results show them as Yomitan does, at the size the dictionary asks for (in px, or em with `sizeUnits`), keeping their aspect ratio, pixelated where the dictionary says so, collapsed until tapped where it wants that, with their description. Anki cards get them too (see [Templates](#templates)).

The order of the dictionaries is their priority, as in Yomitan: results show the definitions, frequencies and pitch accents of dictionaries higher up first. Anki cards see this order too, and so does the default sort list. New dictionaries go to the end; **▲▼** in the list move them. The checkbox in front of each turns it off or on, as Yomitan's switch per dictionary does: one that's off stays installed but is left out of lookups, frequency sorting, Anki's per-dictionary markers and the dictionary info Anki templates get. Collections keep each dictionary's switch.

**Updates**, as in Yomitan: *Check for updates* asks every dictionary whose `index.json` has update links (`isUpdatable`, `indexUrl`, `downloadUrl`) for its latest revision. Jitendex, JMdict (every language and variant), JMnedict, KANJIDIC and the Jiten frequency list have them; JPDB's and BCCWJ's lists don't. Revisions are compared as Yomitan compares them. Newer ones are offered in a list, each with a checkbox, all ticked to start, with a warning on mobile data; the ticked ones are downloaded and imported. Hiroi also checks once a week, when the dictionaries page opens (*Check for updates once a week*, on by default). That check only fetches the small `index.json` files and shows nothing unless it finds updates. When it does, the page shows them at the top with an *Update…* button, and Settings' Dictionaries line counts them, as does the home screen's Settings line. If no dictionary could be reached (no connection), or none has update links yet, it tries again the next time the page opens. Found updates are kept until they're installed, also over a restart. One is dropped once its dictionary changes revision (imported again) or is deleted. Each new version replaces the old one only once it's imported, keeping its place in the order and its switch. An update can change a dictionary's title (Jitendex and JMdict have their date in it). Settings that name it follow: the sorting list, the primary and secondary dictionaries, part of speech filtering, and the card format's `{single-glossary-…}` / `{single-frequency-number-…}` markers. Dictionaries imported before Hiroi kept their `index.json` (before collections) need importing once more to get their links.

**Tap a dictionary** for its settings. **Part of speech filtering** is on by default, as in Yomitan: a deinflected word only finds entries whose part of speech fits the deinflection (食べた finds the verb 食べる). Turn it off for a dictionary that doesn't give parts of speech, so conjugated words find its entries too. **Collapse definitions** is Yomitan's *Collapsible definitions*: *Collapsed* shows the first three lines of each of the dictionary's definitions that has more, faded out, with ▾ under it for the rest; *Expanded* shows them all, with ▴ to fold them; the *Force* ones give every definition the button, however short. Handy for a Japanese–Japanese dictionary's long entries under a short English one.

**Collections**: *Export collection* writes all dictionaries into one zip, in their order and with their switches, saved to a file or sent to an app (a file manager, Drive), and *Import collection* reads one. A collection holds the dictionaries' own files, so importing one is copying them and making their search keys again, with no JSON to parse: much faster than importing every dictionary zip again, on another phone or this one. Collections and dictionaries from Hiroi versions that kept dictionaries in SQLite aren't read; import those dictionaries again. Importing adds the dictionaries that aren't there yet, after the others, and leaves those already imported (by title) as they are. Opening a collection with Hiroi (*Open with*) imports it too. Collections are Hiroi's own; Yomitan's (Dexie) collections aren't read or written.

**How lookups stay fast**: every dictionary file has a table of keys, one per spelling and reading of a term, so a lookup finds the terms for all the forms it tries (as written, as hiragana, deinflected) with one probe each. Definitions are a table of their own: a lookup first reads the small rest of the matching entries, filters them by part of speech and sorts them, and only then reads the definitions of the results it shows. A lookup only searches the dictionaries that have what it needs (terms, frequencies, kanji), and in each only the forms no longer than its longest key, as JL does; the list of dictionaries stays in memory. Importing parses the banks on several threads while one writes them, without a journal, and makes the indexes at the end. Dictionaries imported by earlier versions of Hiroi (before they had files of their own, or while their list was in SQLite) need importing again.

Results look like Yomitan's popup:
- the headword with furigana, each of its kanji underlined (tap one for its card), and its tags (★, *rarely used form*, …), then the inflections it went through (« causative « -た: tap one for what it means, as Yomitan describes it), then a row of tags: Anki status, how often you looked the word up (*3×*), its frequency and its first pronunciation, a pitch accent or IPA (see [Pronunciations](#pronunciations)),
- the definitions, numbered and labelled with their dictionary, styled by the dictionary's own `styles.css` as in Yomitan (Jitendex's coloured labels and example-sentence boxes, for instance), with the dictionary's images.

A long result shows the first 70 lines of its definitions, fading out, then **Show more ▾** for the rest, so the next result is a short scroll away. **Show less ▴** collapses it again and keeps the button where it was. Results only a few lines longer than that show whole. *Results → Long results* sets the number of lines (10 to 200) or turns it off.

To get past a result quickly, **tap its header** (beside the word, its reading, or the ▾ after its buttons): it folds to just that line, and a tap again unfolds it. Its buttons and its word's kanji do what they always do; opening a kanji's card unfolds the result.

The looked-up word is also marked in the box on screen, where the app reports its character positions. Dictionaries imported before styles and images were supported need importing again to get them.

**Kanji cards**: tapping a kanji in a word's headword (勉 in 勉強) opens its card under the word's tags, and tapping it again closes it; each kanji opens on its own. A card shows what the kanji dictionaries say of the kanji as one: their meanings by dictionary, the on and kun readings once with how often each is read so in words (JPDB Kanji's shares: *On ソン 68% · Kun そこ.なう・そこ.ねる 29%*), the readings only words have (*Also in words ぞん 1%*: 大損's), the strokes, grade and other numbers once, and the words written with the kanji. *Results → Kanji* switches to each kanji dictionary on its own, as Yomitan shows them.

**Kanji parts**<a id="kanji-parts"></a>: each kanji card (a kanji tapped in the headword, the **漢字** tab, the kanji of the tapped character) says what the kanji is built from and which kanji are built with it:
- **Parts** 亻(人) + 動: its parts in order, a radical form with the kanji it's a form of.
- **Used in** 働 慟: the kanji with it as a part, or with one of its forms (人: 休, 体 with 亻), those in JIS X 0208's first level (the common ones) first, the rest folded behind **+N**.
- Tap a part or a kanji there for its own card, with the **‹** bar back, as with words in definitions: 勉 → 力 → 動 → 働.
- Every kanji of a word gets a card, also those no kanji dictionary has: theirs show just the parts and Used in.
- A part phones' fonts don't have is shown as its own parts (強: 弓 + 厶 + 虫), or as … if it has none.

The data is [cjkvi-ids](https://github.com/cjkvi/cjkvi-ids)' `ids.txt`, based on the [CHISE IDS Database](https://www.chise.org/ids/), for the kanji Japanese uses (`core/src/main/resources/.../kanji-parts.txt`, 13,000 kanji, made by `scripts/make-kanji-parts.py`). It describes how kanji are put together, not their strokes, so look-alikes such as 土 and 士 (both 十 over 一) or 末 and 未 aren't told apart by it.

**Stroke order and kanji trees**<a id="kanji-strokes"></a>: under the parts, a kanji card's **Strokes 13 ▸** opens its strokes and what it's built from, as Akebi shows them:
- The strokes are drawn one after another, each with its number, over the kanji in grey. Tap them to draw them again.
- The tree of its parts: the parts that have no parts of their own in a row at the bottom, in writing order, each part above those it's made of (働: 亻 and 動; 動: 重 and 力; 重: 千 and 里…).
- Tap a part in the tree to see its strokes in the drawing; tap it again for its own card, as in Parts. Tap the kanji at the top to draw it all again.

The data is [KanjiVG](https://kanjivg.tagaini.net)'s main release (`core/src/main/resources/.../kanji-strokes.txt`, 6,400 kanji, made by `scripts/make-kanji-strokes.py`): its strokes, rounded, and its groups of strokes as the tree. A part KanjiVG splits in pieces, such as 重's 千 (丿 and 一 above 里, its 丨 through it), is one part with all its strokes. Unlike Parts, the tree goes by strokes, so 土 and 士 or 末 and 未 have their own strokes, and it breaks down kanji such as 重 that cjkvi-ids leaves whole. The page only gets a kanji's strokes when its row is opened.

**Conjugations**<a id="conjugations"></a>: a verb or adjective has a **Conjugations ▸** row under its definitions, closed, saying what kind of word it is (*godan verb*, *する verb*, *な-adjective*…), as Akebi has. Opening it shows a table of its forms: present, past, て-form, volitional, imperative, ば and たら conditionals, たい, potential, passive, causative, causative-passive and the ます-stem (for い-adjectives: the adverb, そう and さ forms instead; for な-adjectives: だ, じゃない and ではない, な before a noun, に…), each affirmative and negative, the polite forms under the plain ones. When the text was a conjugated form, that form is in bold (書かなかった). The table is made from the dictionary's part of speech (Yomitan's rules v1, v5, vs, vk, vz, adj-i), the irregular verbs told apart by their spelling: 行く's 行って, ある's ない, くださる's ください and くださいます, 問う's 問うて, くれる's くれ, 来る, 信ずる. Dictionaries leave some out of the rules, so their tags and definitions are read for JMdict's parts of speech too: する nouns (勉強 shows 勉強する's forms, as does any word found as a する verb), な-adjectives (静か), 愛する's kind (愛さない) and いい's (格好いい: 格好よくない). A noun that's both a する verb and a な-adjective (心配) has both tables, in the order the dictionary gives its parts of speech, the する verb first if it was found as one.
- The row's summary says which form was looked up (*godan verb · Past, negative*), or which one in the tables it's a form of and the steps from there, as Yomitan names them (壊れちゃった: *Completed (てしまう) + -た*, with 壊れちゃう in bold); opening it scrolls to it.
- Tap a form's name (Potential, Causative-passive…) for what it's for, with an example; tap again to hide it.
- Verbs have an **Honorific** and a **Humble** row (尊敬語 and 謙譲語), with their polite forms: the verb's own words where it has them (食べる and 飲む: 召し上がる, いただく; 行く: いらっしゃる, おいでになる, 参る, 伺う; 言う, 見る, 知る, 会う, 聞く… about twenty verbs), else 〜なさる and 〜いたす for する verbs, else the regular お〜になる and お〜する (the humble one only for transitive verbs), marked *(guessed)*: not every verb uses them. What happens rather than what people do gets none: the intransitive verb of a pair (壊れる, 開く, 始まる), but for some that people do (帰る, 乗る, 座る…). Verbs whose ます-stem is one kana (出る, 似る) and honorific verbs themselves get none either.
- **More forms ▸** under the table has the forms made with them (every one Akebi's conjugator lists, and a few more), folded by what they're made from; each group says how many it has and its first endings (*て-form 17 ている・てる・てしまう…*), and opens on a tap:
  - *て-form*: ている and てる, てある (transitive verbs only: 窓が開けてある), てしまう, ちゃう and ちまう, ておく and とく, てみる, てあげる, てくれる, てもらう, ていく, てくる, てから, ても, てほしい, てもいい and てもかまわない (なくてもいい, なくていい), てはいけない, てはならない, てはだめ and ちゃだめ, てよかった, てすみません;
  - *ます-stem*: ながら, そう, やすい, にくい, すぎる, たがる, はしない and やしない, がち, 方, に行く, に来る, やがる, まして, ましたら and ますれば;
  - *た-form*: たり, たばかり, たほうがいい, たらどう and てはどう, たことがある;
  - *Negative*: なければならない, なければいけない, なくてはならない, なくてはいけない, なきゃ and なくちゃ, ずに, ず and ぬ, ん, なかろう;
  - *Dictionary form*: の and こと, と, なら, から and ので, そうだ (hearsay), みたい, らしい, ことができる, ことがある, ことにする, ことになる, 前に, べき (する: すべき too), まい, が早いか, ともなく;
  - *Commands*: なさい, な (食べな), and よ (食べよ, 勉強せよ) for ichidan verbs and する, whose written imperative isn't the spoken one;
  - *Other*: ばよかった and なければよかった, the potential without ら (食べれる) for ichidan verbs and 来る, the short causative (書かす).

  For adjectives: すぎる, なる, する and ても (でも), not grouped. It opens by itself when the form looked up is one of them (食べている), and so does that one's group.
- A verb that has an intransitive or transitive partner says so above the table (開ける: *Transitive (takes an object) · intransitive: 開く*); tap the partner to look it up. It says *(guessed)*, as the pairs are found by a rule, not listed by the dictionary: the 816 pairs (`core/src/main/resources/.../verb-pairs.txt`, made by `scripts/make-verb-pairs.py`) come from Jitendex: JMdict doesn't link such verbs, but says whether each sense is transitive. Two verbs make a pair if they're written with the same kanji read the same, one's first sense is intransitive and the other's transitive, and their okurigana differ as such pairs do (上がる/上げる, 開く/開ける, 焼ける/焼く, 落ちる/落とす, 溶ける/溶かす, 乾く/乾かす, 壊れる/壊す, 通る/通す…). Potentials and passives JMdict lists as words (頂ける, 飲まれる, 眠れる) are left out; a few pairs whose kanji is read differently (出る/出す, 消える/消す, 入る/入れる, 聞こえる/聞く) are added by hand.

Every form, except those Yomitan has no rules for (-ないで, -な, -です, -ください, the more forms of two words or with a particle such as てみる or ことがある, and the honorific and humble words), deinflects back to the word with Yomitan's rules, which the tests check; for all of Jitendex's verbs and adjectives they do, but for honorific compounds (ご覧なさいます) and 愛する's kind, which Yomitan doesn't take back.

**Words with it**<a id="words-with"></a>: every word (kanji, or more than one kana) has a closed **Words with 勉強 ▸** row under its definitions. Opening it shows the other words written with it, in a line each: those that start with it (*勉強…* 勉強中, 勉強家…), those that end with it (*…勉強* 猛勉強, 受験勉強…) and those with it inside (*…勉強…*), the commonest first by your frequency list, as written (not by reading: する has 接する, not 鋭い), each word in the first line it fits. Tap one to look it up, with the **‹** bar back, as with words in definitions. A line with more than 12 ends in **All ›**, which shows them all as a wildcard search would (`勉強*`, `*勉強`, `**勉強**`, see [Search](#search)), also with the bar back. The words are found when the row is opened; the first time it's opened, suffix search's keys are made, which takes a while once on big dictionaries.

**Tabs** above the results show them in parts, once there's more than one:
- **All**, as usual, then one tab per language of the dictionaries' definitions: **国語** for Japanese–Japanese dictionaries, **EN**, **DE** and so on for the others. A dictionary that doesn't say its language goes by its definitions: Japanese ones in 国語, ones in Latin letters in EN.
- A tab shows the same results in the same order, with only its dictionaries' definitions. Results without any are left out. Each tab says how many results it has. A tab without any isn't shown for that lookup, and with only All left there's no bar.
- **漢字** shows each word with its kanji (meanings, readings, strokes) instead of its definitions, if a kanji dictionary is on.
- The tab you choose stays for the next lookups, and for words looked up in definitions. If a word has nothing in it, its results show in All, and the next word with something in it shows in your tab again.
- Dictionaries that aren't of words have a tab of their own: **名前** for names (JMnedict), **文法** for grammar (Bunpro, DOJG, 日本語文型辞典), **百科** for encyclopedias (Wikipedia, Pixiv). Their kind is read from the title, the description, or name tags like JMnedict's (fem, surname, place); **⋮ → Kind…** on a dictionary sets it by hand, the detected one marked.
- Names and encyclopedias show only for text no word matches as much of: 春 shows the word, not the name Haru, but 田中 is a name if no dictionary has a word 田中, and 東京大学 a Wikipedia article if no word is that long. Set such a dictionary to *Words* for all its entries.
- **⋮ → Tab…** on a dictionary puts it in another tab, with any short name (e.g. 大辞林 and 明鏡 in 国語).
- ＋ Anki works the same in every tab: cards get the definitions of all dictionaries, as in Yomitan.

**Comments** are your own notes on a word: **✎** beside a result's buttons opens a box to write one (several lines if you like). It shows under the word, tinted, every time you look it up, in the overlay and on the search page; tap it or ✎ to change it, and empty it to remove it. A comment is the word's in its reading (生 as なま and as せい have their own), the same in every profile, and kept on the phone in `comments.json` (not in the settings backup). A card gets it with `{comment}`.

**Words in definitions** can be looked up too, as Yomitan's nested popups do, which helps most with Japanese–Japanese dictionaries:
- Tap a word in a definition, an example sentence or a kanji's meanings. Its results show in place of the ones it's from, with a **‹ word** bar at the top to go back. Android's Back does the same, keeping where you'd scrolled.
- Links to other words (Jitendex's cross-references) look up the word they go to.
- This goes as deep as you like, and ＋ Anki works on any of them (the card's sentence is from the definition).
- Long-pressing still selects text in a definition.

A lookup works like Yomitan's: starting at the tapped character, it tries the longest text first, both as written and deinflected. A deinflected form only matches entries whose part-of-speech rules fit (`v1`, `v5*`, `vk`, `vs`, `adj-i`). The deinflection rules are [Yomitan](https://github.com/yomidevs/yomitan)'s own (`japanese-transforms.js`). `scripts/update-yomitan-transforms.mjs` exports them to `core/src/main/resources/.../japanese-transforms.json`, and `LanguageTransformer.kt` is a Kotlin port of Yomitan's engine. The script also records Yomitan's results for sample words, and `YomitanParityTest` checks the port returns exactly the same. One addition: する verb forms also match the noun (勉強した → 勉強), since dictionaries list those verbs under the noun. Two more, as [JL](https://github.com/rampaa/JL) has them, for archaic verbs Yomitan's rules leave out:
- classical す verbs (JMdict's *vs-c*: 死す, 宣す, 灰燼に帰す) go as する does: 死せず, 死すれば, 死せよ, 死した → 死す. Jitendex gives them the rules of a する verb, so any entry written with す and those rules (or tagged `vs-c`) takes them;
- yodan verbs in る (*v4r*: おじゃる, 恐る, 漁る read すなどる) go as godan verbs do: おじゃらぬ, おじゃった, 恐らず. Jitendex gives them no rules, so they're the 39 words JMdict tags so (`core/src/main/resources/.../yodan-verbs.txt`, made by `scripts/make-yodan-verbs.py` from Jitendex), or an entry tagged `v4r`.

*Results → Lookups* has Yomitan's two limits: the **text scan length**, how many characters from the tapped one a lookup reads (16, so no word longer than that is found), and the **maximum number of results** (32).

Text written another way than the dictionary has it is found too, as [JL](https://github.com/rampaa/JL) and Yomitan find it:
- half-width kana and squared words: ｶﾞｯｺｳ → 学校, ㍿ → 株式会社;
- Latin letters and digits in either width: Tシャツ → Ｔシャツ, CD → ＣＤ;
- iteration marks: 人〻 → 人々, こゝろ → こころ, いすゞ → いすず, 時時 → 時々;
- katakana as hiragana, and text all in kana as katakana: ごみ → ゴミ;
- emphasis collapsed, as in Yomitan: すっっごーーい → すっごーい or すごい (凄い);
- long vowel marks and drawn-out small vowels: セーソー or セ〜ソ〜 → 清掃 (after an e or o sound, ー is tried as both vowels, せい and せえ).

Text as written comes first, then the fewer changes, as Yomitan sorts its text processing. A lookup can start on a Latin letter or digit, as in Yomitan's popup, when there's Japanese text within the text scan length (see below): tapping the T of Tシャツ finds Ｔシャツ. If no word starts there, it's not looked up. The search page starts from Latin letters joined to the first Japanese character in the same way.

Two more, as JL finds them, matched against the dictionaries' own spellings and readings:
- **Mixed spellings** (mazegaki), with some of a word's kanji in kana, as newspapers write the kanji outside the jōyō list: 改ざん → 改竄, ぼう大 → 膨大, 覚せい剤 → 覚醒剤. The kana have to be the reading of the kanji they stand for. They're only tried when the text as written doesn't find a word past its first kanji, or past its first two or more kana, and not when a particle follows the kanji (本を).
- **Censored characters** (fuseji), any of ○ × ● ◎ □ ※ ＊ and the like, stand for any one character: ク○ガキ → クソガキ, ○ね → 死ぬ. Text that starts with one needs suffix search, which the search page sets up the first time you search for `*…`.

Both come after words found as written of the same length.

To move to a newer Yomitan release:

```bash
node scripts/update-yomitan-transforms.mjs 26.11.2.0
```

### Frequency lists

Frequency lists (JPDB, BCCWJ, Innocent Corpus, …) show as a tag per list, with all of a list's values for the reading (`JPDB 1234, 5678㋕`), on words and, from `kanji_meta_bank` files, on kanji. With **Average frequencies** on (as it is unless you turn it off), a word in more than one list shows one *Average* tag instead, the harmonic mean of each list's lowest value, as Yomitan's option of that name does; tap it (*+3* says how many lists there are) for each list's tag, and again to hide them. Lists of occurrence counts are left out of the mean.

### Pronunciations

Pitch accent dictionaries (Kanjium, NHK, …) and IPA dictionaries show as Yomitan shows them: a dictionary's tag and then its pronunciation of the word's reading, with that pronunciation's own tags (東京, 名, …). Only the first one shows, in the row of tags; *+2* after it says how many more there are and shows them all, a line per dictionary under the tags, each with all its pronunciations (*−* hides them again). IPA shows as the dictionary writes it, `[to̞do̞kɯ̟]`.

For pitch accents, *Results → Pitch accents* has Yomitan's three forms, alone or together:
- **downstep notation** (on by default): the reading with a line over its high morae that drops where the pitch does. A nasal mora gets a small circle and its kana loses its dakuten (か゚), and a devoiced one gets a dotted circle, when the dictionary says so;
- **position notation** (on by default): where the pitch drops, as `[2]`; `[0]` is heiban;
- **graph** (off by default): a dot per mora, high or low, and a triangle on a dashed line for the particle after the word. The last high mora before a drop is a ringed dot.

They're drawn with Yomitan's own markup and styles. Dictionaries that give a pattern of H and L per mora instead of a position work too. With all three off, the results show no pitch accents. These options are only for pitch accents: IPA always shows, as in Yomitan.

**Result sorting** works like Yomitan's: results are sorted by how much of the text they match, then whether they needed the text read as hiragana, then the number of conjugation steps, then whether the headword is spelled as matched. After that comes the chosen frequency list, then dictionary order, then the entries' scores. A frequency list sorts in one of two ways:
- lower values first, for ranks;
- higher values first, for occurrence counts.

Choosing a list picks the way from its `index.json` (`frequencyMode`: `rank-based` or `occurrence-based`). For lists that don't say, Hiroi compares their values for common and rare words, with the same words Yomitan uses. Words without a value in the list come after those with one. Until you choose one, Hiroi sorts by the first frequency list you imported; choose *none* to sort without one.

**Result grouping** works like Yomitan's *Result grouping mode*:
- **No grouping:** every definition is a separate entry.
- **Group term-reading pairs** (the default): definitions for the same term with the same reading are grouped together.
- **Group by term:** definitions for the same term are grouped together, whatever the reading (日: ひ・にち).
- **Group related terms:** related terms that share the same definitions are grouped together, e.g. other spellings and kana forms. Set the **primary dictionary** to one with related term information (JMdict, Jitendex): its entries with the same sequence number are one result. Other dictionaries' definitions for the same headword (term and reading) join it. The **secondary dictionaries** are also searched for the related headwords, so their definitions come along too.

A result can then have several headwords. Definitions for only some of them are marked "… only", and a definition repeated for several headwords is shown once. Anki cards get the result as Yomitan would make it in that mode (`{expression}`, `{reading}`, `{furigana}` and the glossary's "(… only)"). As in Yomitan, the primary dictionary needs to be turned on; Hiroi doesn't use a turned-off dictionary only for grouping.

Without *Group related terms*, a word's other spellings are one result with it, a row of buttons above the headword to choose between them: いつ・何時, 寿司・鮨・鮓, 足がつく・足が付く. They're the entries of the same dictionary with the same sequence number and reading (the spellings Jitendex lists as the word's forms), which would otherwise be results of their own among the word's homophones (何時 after 五 and 凍つ), or not results at all where the text doesn't match them: 足がついた finds 足がつく, and with it 足が付く, as found the same way. Choosing one shows its headword, tags (rarely used, ateji) and definitions, and ＋ Anki then makes the card with that spelling.

Tags (the headword's, the definitions', the pronunciations' and the kanji's) show as in Yomitan, with what the dictionary's tag bank says about them. Each has its category's colour (part of speech, popular, archaism, …). Tapping one shows its notes at the bottom of the results, as Yomitan's tag notification does (★: *high priority entry*); a tag without notes shows its name. A headword tag that's only for some of a result's headwords also names those. Dictionaries imported before tag banks were supported need importing again to get their tags' categories and notes.

The tags naming a dictionary can be tapped too, and say what Yomitan's say, from the dictionary's `index.json`:
- a definition's dictionary: its title, revision, author, description, address and number of terms;
- a kanji's dictionary: the same without the revision, and its number of kanji;
- a frequency list: its title and how many values it has;
- a pitch accent or IPA dictionary: its title.

A renamed dictionary's tags still say its own title.

**Compact tags** (*Anki card templates…*, off by default) is Yomitan's option of that name, for the results as for cards. A definition leaves out the part-of-speech tags that are the same as those of the previous definition from its dictionary. It also leaves out the name of a dictionary that one of the definitions before it already names.

## Search

*Search dictionaries* on the main screen (or long-press Hiroi's launcher icon → *Search*) opens a search page like Yomitan's. Type or paste Japanese and the results come up as you type. Romaji is searched as kana, as in Yomitan's search box: `taberu` → たべる, upper case for katakana (`TEREBI` → テレビ), `nn`/`n'` for ん, `-` for ー; the **a→あ** button switches that off. The results are for the text from its first character, so a sentence gives its first word and a conjugated form its dictionary form (食べさせられた → 食べる). The text is shown below the search box too, with furigana over its words, the matched word highlighted and the words you have in Anki marked; tap any character in it to look up the word starting there. Its words are found as Yomitan's search page finds them with its scanning parser: from the start, the longest word your dictionaries have at each place, conjugated forms included, so the furigana are only as good as your dictionaries. Yomitan can also split the text with MeCab, a separate program on the computer; Hiroi can't. Results look and work as in the overlay, with ＋ Anki and Open in Anki (the card's sentence is the searched text). Under each result, *Kanji* folds out its word's kanji as your kanji dictionaries have them: meanings, readings, strokes, grade, frequency (KANJIDIC), the words they're common in and how often each reading is (JPDB Kanji).

English or German finds Japanese words by their meaning: `eat` finds 食べる, `Haus` finds 家, `Mädchen` finds 女の子, the words whose definitions fit best first. This searches the dictionaries whose definitions are in English, German or another language of Latin letters (Jitendex, JMdict, Wadoku, …), which Hiroi tells from their `index.json` or their text when importing them; dictionaries imported before need importing again for it. Several words find the definitions with all of them (`to eat`), and the last word counts as the start of longer ones too (`hous` → house, household). Case and accents don't matter (`fur` finds *für*), nor does the language: `gift` finds 贈り物 and also 毒 (German *Gift*). Text in Latin letters is searched every way it can be meant, in sections of small tiles (reading, word, first glosses; darker for common words) that open into the whole result when tapped, as Akebi shows them. A word found by its meaning shows the definitions the meaning is in; **Full entry** under them unfolds its other definitions, from the other dictionaries too, as looking up the word shows them (`dach` finds 屋根 by JMdict German's *Dach*, and Full entry adds JMdict's *roof*), and a card from it gets the whole entry. The sections: with **a→あ** on, the Japanese word the romaji reads as in full (`taberu` → 食べる), and the words of its meaning; a common Japanese word comes first, else the meaning (`house` → 家 before 法施, ほうせ). If neither finds anything, spellings one letter away are searched, one left out, put in, changed, or two swapped: *Did you mean water?* for `wter`, *beautiful* for `beatiful`, *house* for `hosue`, and as romaji 食べ物 for `tabemonoo`.

**Words it's the start of**, as Akebi's *Auto-complete*: a word typed (kana and kanji, up to 8 characters; one kana is too little, one kanji enough) comes with the words that start with it first, as tiles above its own results: 十 has 十分, 十年… and then 十. Up to 6, the commonest by your frequency list first, without the results' own. Text that's no word yet shows them too (べんきょ: 勉強). The results stay first for what takes the first result (the recent searches, auto-played audio). **Words containing 十分 ›** under the text searches `*十分*`, as Akebi's *Find containing*.

**Wildcards** find words as written (not deinflected), by expression or reading, the shortest first, then sorted as other results, as Akebi's: `*` stands for any number of characters and can be anywhere, two or more for at least one less (`**` at least one), and `?` for exactly one, each in either width.

| Query | Finds |
|---|---|
| `食べ*` | words starting with 食べ: 食べる, 食べ物… |
| `*べる` | words ending in べる: 食べる, 調べる… |
| `*感謝*` | words with 感謝 in them: 感謝, 大感謝祭… |
| `食?る` | 食, one character, る: 食べる, 食える |
| `食**` | 食 and at least one more character |

A pattern with text at its start looks only at the keys starting with it; one with text only at its end, at suffix search's keys, made once on first use; one with neither (`*感謝*`, `??感`) at every key of every dictionary, which takes longer with big ones. The longest text without wildcards is what's highlighted and what a card's sentence is. In text from another app, a link or the clipboard, `?` and `？` are question marks (本当？), not wildcards; `*` still is.

**Clipboard**: new Japanese text on the clipboard is searched when the page comes to the front, as Akebi's *Auto paste*, with *Searched the clipboard's text · Undo* for a few seconds; Undo puts back what was there and leaves the search out of the recent ones. Not text copied on the page itself, not text marked as sensitive (passwords), not over 300 characters, and not when the page opened with text of its own. The first time, only text copied in the last 10 minutes. **📋** beside the search box turns it off (on by default, per profile). Android shows "Hiroi pasted from your clipboard" each time Hiroi reads it, which it only does for new text.

Other apps can send text there: select it and choose **Hiroi search** in the selection menu (Android's `PROCESS_TEXT`, like the dictionary apps Hiroi's own *Look up* offers). A link can too: `hiroi://search?q=食べる` opens the page searching 食べる, from an Anki card in AnkiDroid or a web page. On a card, for the card's word, and only on the phone (AnkiDroid gives the card's `<html>` the classes `mobile android`):

```html
<a class="hiroi-search" href="hiroi://search?q={{text:Expression}}">Hiroi</a>
```
```css
.hiroi-search { display: none; }
.android .hiroi-search { display: inline; }
```

**A link to one word**, as Akebi's `akebi://word` links: `hiroi://word?term=十分&reading=じゅうぶん` opens the page on just that word's results, not its homographs (十分 read じっぷん) or the shorter words in it; `reading` can be left out for any reading. If the dictionaries no longer have that word, it shows what a search of the text finds. The card marker `{word-link}` is that link for the card's word (escaped for an `href`):

```html
<a class="hiroi-search" href="{word-link}">Hiroi</a>
```

While nothing is typed, the page lists your **recent searches**, the latest first, each with the word it found (たべさせられた → 食べる・たべる); tap one to search it again. A search is kept once its results have shown for two seconds or another search follows it, and right away when you press the keyboard's search key, tap a character in the text or send text from another app. Typing on keeps one search, not every step: たべ, then たべさせられた, is just たべさせられた. Searches that find nothing aren't kept. **✕** removes one, **Clear all** all of them; it keeps the last 100. They're on the phone only, shared by all [profiles](#profiles), and not in the [settings backup](#settings-backup).

### Kanji

*Kanji* on the main screen has the kanji three ways, each a tab: **JLPT**, **Radicals** and **Write**.

**JLPT**: the kanji by JLPT level, N5 to N1, then the Jōyō kanji the JLPT lists don't have, the name kanji (jinmeiyō) and every other kanji of your words in Anki, so none of yours is missing; the commonest first in each. The bar at the top jumps to a level. Each kanji is coloured as the marks colour your words (*Anki → Marks…*: Mature, Learning, New…), by the best known of your words with it, with how many there are in its corner, and each level says how many of its kanji are yours, by rule. The words are the marks' last sync (the page syncs when the overlay would). **List** shows a row per kanji instead: your words with it, the best known first, underlined in their colour, then common words written with it (that start or end with it, the commonest first by your frequency list), found as the row scrolls into view. A tap on a kanji opens its card, as the overlay shows it, and a tap on a word looks it up. A kanji's card, here and in the overlay's results, has an **In your deck** line with your words with it, each underlined in its colour; a tap looks one up.

**Radicals**: finds a kanji by its parts, as Akebi and Jisho do. The radicals are in rows by their strokes; tap the ones the kanji has, and the kanji with all of them show above (the fewest strokes first, coloured as in the grid), while the radicals none of those kanji have are dimmed. Tap one again to drop it, *Clear* for all. Type in the box to find a radical by name: its meaning (mouth, tree), its Japanese name (くち, さんずい, in kana either way) or a name of your own: long-press a radical to give it some ("box" for 口), kept with the settings.

The JLPT levels are [Jonathan Waller's lists](http://www.tanos.co.uk/jlpt/) (CC BY), via [kanji-data](https://github.com/davidluzgouveia/kanji-data) (MIT); the grades, strokes and frequency are KANJIDIC's, the radicals EDRDG's RADKFILE (`core/src/main/resources/.../kanji-levels.txt` and `radicals.txt`, made by `scripts/make-kanji-lists.py`).

#### Writing a kanji

The **Write** tab (also the launcher icon's long-press → *Write kanji*) finds a kanji you can't read by writing it. Write it in the box with a finger, and after each stroke the kanji it may be show in a row above it, the likeliest first. Stroke order and the number of strokes don't matter much. Only kanji, radicals and strokes are offered, no kana, letters or words: a Kangxi radical (⼝) shows as its kanji (口), and the kana that look like a part (ロ, ハ, ノ) as that part (口, 八, 丿). Tap one to see its entry in your kanji dictionaries under the box, as 漢字 shows it in the results, with its parts, the kanji built with it and its strokes; without one that has it, the card has only its parts. The words written with it aren't shown: search the kanji for those. The strokes stay, so another of the kanji can be tried; beside the box, ↶ takes back the last stroke and ✕ clears it for the next kanji. It's Google ML Kit's on-device handwriting recognition: its Japanese model is downloaded from Google the first time the page opens, and after that recognizing needs no network.

## Audio

Each result has a 🔊 button that plays the word, as in Yomitan. It tries the **audio sources** in their order and plays the first recording one has (*Dictionaries → Audio → Sources*):

| Source | |
|---|---|
| JapanesePod101 | The default, as in Yomitan. Its "no audio for this word" recording is recognised (by its SHA-256, as Yomitan does) and skipped. |
| LanguagePod101 | JapanesePod101's dictionary, searched for the word: its recordings of the word with the same reading (of a word in kana, all of them). |
| Jisho | The recording on jisho.org's page for the word. |
| Lingua Libre | Recordings of the word by Lingua Libre's speakers, on Wikimedia Commons, named by who recorded them. |
| Wiktionary | Wiktionary's recordings of the word, on Wikimedia Commons. It has few Japanese ones, mostly named in romaji, so a search by the word rarely finds one. |
| Custom URL | A URL with `{term}`, `{reading}` and `{language}` (`ja`) filled in, whose answer is the audio. |
| Custom URL (JSON) | A URL answering with Yomitan's audio list, `{"type": "audioSourceList", "audioSources": [{"url": …, "name": …}]}`, e.g. a local audio server made for Yomitan. |
| Local audio database | Recordings on the phone, without internet: the `android.db` of the [Local Audio Server for Yomitan](https://github.com/yomidevs/local-audio-yomichan) Anki add-on (see below). |
| Text-to-speech | The phone's Japanese voice, for the word or for its reading. |

Long-press 🔊 for Yomitan's audio menu: every source and recording, marked *(none)* where a source has nothing, to play one. The one picked is also what the result's Anki card gets for `{audio}`; without a pick, `{audio}` takes the first recording the sources have. Text-to-speech can't go on a card, so it's skipped there.

The other options are Yomitan's too:
- auto-play the first result's audio when results show;
- volume;
- a fallback sound when no source has audio (none, a click or a bloop, Yomitan's sounds);
- turning the button off.

**Local audio database**: the recordings most Yomitan users keep on their computer (JapanesePod101, NHK 2016, Shinmeikai 8, Forvo; 3–5 GB), offline on the phone, without a server app. Hiroi doesn't download them; set them up yourself:
1. Set up the [Local Audio Server for Yomitan](https://github.com/yomidevs/local-audio-yomichan) add-on in desktop Anki, with its audio collection, as its instructions say.
2. In Anki: *Tools → Local Audio Server → Generate Android database*. This makes `android.db`, all the recordings in one file (the one [AnkiConnect Android](https://github.com/KamWithK/AnkiconnectAndroid) uses too).
3. Copy it to the phone and choose it under *Audio → Local audio database → Choose android.db…*: Hiroi copies it into its own files (it then needs the space once more until you delete the copy you chose). Or copy it there yourself, over USB, to `Android/data/io.github.kvth.hiroi/files/android.db`.

It then becomes the first audio source (once: if you remove it from the sources, it stays removed). The page shows how many recordings each of its sources has, and *Order…* sets which is tried first, NHK16 first by default, as in the add-on. Its recordings are found as the add-on's server finds them, by the word and its reading. Each is named as the add-on names it (*NHK16 たべる [2]*, *Forvo (akitomo)*) in the long-press menu, and goes onto cards as it is: usually Opus, which AnkiDroid and desktop Anki play but AnkiMobile (iOS) and AnkiWeb don't (use the add-on's MP3 collection for those).

Recordings are downloaded once per lookup and played on the phone; nothing else is sent anywhere. The word goes to the sources that are asked for it: JapanesePod101's dictionary (LanguagePod101), jisho.org, Wikimedia Commons (Lingua Libre, Wiktionary) or your custom URL.

## Sharing

**Share** in the panel opens a menu. At the top you pick which text it's for:
- the **word** you looked up;
- its **sentence**;
- the **box**: all of the panel's text (with the boxes joined to it), or **all** boxes;
- your **selection**, if you selected text in the panel.

It starts with your selection, otherwise the word. Below are the places to send it:
- **Copy**.
- **Share…**: Android's share sheet, for any app.
- **Your targets**, in their order (*Sharing → Share targets* in the setup screen, or *Edit targets* in the menu). Add one from the presets: DeepL, Google Translate, ChatGPT, Claude, Jisho, Google. Or add an app, sent the text directly (anything that takes shared or selected text), or a custom URL with `{text}` and `{target}` (the translation language's code). Each target also has what it sends: `{text}` as it is, or words around it, e.g. ChatGPT's and Claude's preset prompt *"Explain this Japanese text in {language}: its meaning, vocabulary and grammar."* A link opens in the app that handles it (DeepL's, ChatGPT's), or in the browser.

## Translation

Yomitan has no translation; this is Hiroi's own. In the overlay, **文A** in a box's row of icons translates the box in the panel (with the boxes joined to it, or every box's text after *All*), under its text; tap it again to hide the translation. On the search page, a **文A Translate** line under the text translates it.

**Translate the whole screen**, as Google Lens does: tap the round button, then its **文A** icon. Every box's text is translated and drawn over it, where the text was: on its background and in its colour (white on a dark picture stays white on dark), as big as its characters at most, filling the room the text took, so the screen reads in your language. OCR's boxes take the colours OCR found; the app's own text takes them from the screen as it was frozen (dark on white on a live screen). A translation that doesn't fit gets smaller, and then more room: a column of vertical text wider, other text taller. Each box is translated as one text, its lines run on, with the services below (three boxes at a time), and drawn as soon as it's back; the round button spins until all are. Boxes joined by hand are translated as one; where they're apart (speech bubbles), each gets its share of the translation. Tap a box to read it as it is: that box shows its own text while the panel has it, for lookups as usual, and the others stay translated. Hold a finger outside the boxes to see the screen without translations; tap **文A** again for the original. Marks, furigana and words underlined don't show under translations. Translate stays on when you scroll the app below with two fingers, and translations are kept while the overlay is open, so boxes read again or joined only send what's new.

Tap it to translate, or turn on *Translate automatically* (*Translation* in the setup screen). The translation language can be picked there, English by default. Long-press the translation (or the box's **文A**) to use another service, open the text on the [Translate page](#translate-page), send it to a translation app, or copy the translation.

The **services** are tried in their order until one has a translation:

| Service | |
|---|---|
| Firefox's models (on this phone) | The default. Mozilla's [Firefox Translations](https://github.com/mozilla/translations) models, the ones desktop Firefox translates web pages with, run on the phone by [slimt](https://github.com/DavidVentura/slimt). They're downloaded from Mozilla once, on first use or with *Download* in the setup screen: Japanese → English is about 70 MB, and another language about 40 MB more, as Firefox translates through English (Japanese → English → German). After that translating needs no network, at under a tenth of a second a sentence (the emulator). Good for plain sentences; names and slang come out less well than with DeepL. |
| LFM2 (on this phone, better, slower) | Liquid AI's [LFM2-350M-ENJP-MT](https://huggingface.co/LiquidAI/LFM2-350M-ENJP-MT), a small language model made to translate between Japanese and English, run on the phone by [llama.cpp](https://github.com/ggml-org/llama.cpp). It gets casual speech, slang and names right more often than Firefox's models, but takes a second or two a sentence, so it only translates single sentences (the panel's, the Translate page's, cards'); 文A translates the whole screen with the next service. Its model (230 MB, LFM Open License) and llama.cpp are in the APK, and the model is read from it as it is, nothing downloaded; `./podman-build-apk.sh --no-lfm2` builds without them (see [Build](#build)), and LFM2 isn't offered then. Other languages go on from English with Firefox's models (Japanese → English by LFM2 → German). It needs an ARMv8.2 processor with dot products (phones from about 2018 on). Put it first to use it always, or below Firefox's models and long-press a translation to try it. |
| DeepL | DeepL's API with your own key (API Free: 500,000 characters a month; keys ending in `:fx` go to the free server). Very good translations. |
| LibreTranslate | A [LibreTranslate](https://libretranslate.com) server, e.g. your own, with an API key if it wants one. |
| Custom URL | A URL with `{text}`, `{source}` (`ja`, or on the Translate page the language translated from) and `{target}` filled in. Its answer is the translation: plain text, or JSON with it in `translatedText`, `translation`, `text` or `result` (also in a list or one level down). |
| Send to a translation app | Opens Google Translate, DeepL or any app that takes Android's *translate* or *process text* intent. You pick the app once; long-press to pick another. As the first service, a tap sends the text there instead of translating it in Hiroi. |

Hiroi used Google's ML Kit on the phone before. On 32 sentences (manga and game lines, names, slang, signs, news), ML Kit got 8 right and left words out or got 17 wrong (胸が大きい came out "Chest"), Firefox's desktop models 24 and 3, in about the same time on the emulator. Firefox for Android's own Japanese model is smaller and a little worse (20 and 4), so Hiroi takes the desktop one. LFM2 got 27 right and none wrong, at about 0.4 s a sentence on four of a desktop processor's cores; Tencent's Hy-MT2 1.8B did as well but five times slower, and quickmt, FuguMT, ElanMT and Sugoi (research use only) did no better than Firefox's models and slower.

Except with Firefox's models, the text you translate goes to that service. Translations are cached while Hiroi runs, so tapping the same sentence again sends nothing. API keys stay on the phone: they're left out of Android's backups.

**On cards:** `{sentence-translation}` in a field (it's in the field editor's **{…}** menu) puts the translation of the card's sentence there, with the same services. It's translated only for card formats that use it. If no service has a translation, the field stays empty and Hiroi says why.

**DeepL** gets more than the text: the text around it as context, which DeepL doesn't count against your characters (a sentence's box, a box's other boxes, the rest of the screen for 文A, up to 4,000 characters), so a pronoun or a speech bubble's half-sentence comes out right more often. 文A sends it ten boxes in one request. *DeepL's formality* (*Translation*) asks for more or less formal translations where the language has the difference: Japanese (です・ます or the plain form), German, French, Spanish, Italian, Dutch, Polish, Portuguese and Russian. *Translation* also shows how much of the month's characters your DeepL key has used, asked of DeepL when the page opens.

### Translate page

**Translate** on the home screen (or in the launcher icon's long-press menu) is a translator of its own, as DeepL's app is, between Japanese and one other language (the language at the top, the panel's at first). It translates as you type, once you pause: text with kana (or kanji, unless the other language is Chinese) from Japanese, anything else into Japanese, so the same box goes both ways. With the services in their order, as above; *Every service's translation* (with more than one service) shows each one's at once, to compare. Below a translation: **Copy**, **Share**, and for Japanese, **🔊** (the phone's Japanese voice) and **📖** (the search page with the text, its words with furigana, tap one to look it up). **⇄** puts the translation in the box, translating it back. **📋 Paste** translates what's copied. What you translate is kept under *Recent* (on the phone, at most 100), shown while the box is empty: tap one to see it again (no service is asked), long-press to remove it.

Text from other apps comes to it in several ways:
- **Hiroi translate** in any app's text selection menu. Where the text can be edited (a message you're writing), **Replace** puts the translation in place of the selection: write in English, select it, *Hiroi translate*, *Replace*, and it's Japanese.
- **Share** text with *Hiroi translate*.
- Android's **translate** action: apps that offer to translate with the phone's translation app can pick Hiroi.
- **🖼 Picture**, **📷** (the [camera](#camera-and-pictures), in Translate), or a picture shared with *Hiroi translate*: it opens in the overlay, fitted to the screen, OCR reads it and every box is translated over it as [Translate the whole screen](#translation) does, for a photo of a menu or a manga page. Tap a box for its own text and look its words up, as on a screen; Back closes it.
- In the overlay, long-press a translation for **Open in Translate**.

## Camera and pictures

**Camera**, on the home screen (or in the launcher icon's long-press menu), reads text through the phone's camera, as Google Lens does. What the camera sees fills the screen; the shutter takes a photo, which opens in the overlay as a screen does, cropped to what the screen showed, so the boxes are where you saw the text. OCR reads it, and then:
- with **Aあ Text**, tap a box and look its words up, make cards, correct it, as on a screen;
- with **文A Translate**, every box is translated over the photo ([Translate the whole screen](#translation)); tap a box for its own text.

The camera remembers which was chosen last (the Translate page's 📷 always starts in Translate). Pinch to zoom, tap to focus, and **⚡** switches the flash between off, auto and on. Closing the overlay goes back to the camera for the next photo; the camera is off while the overlay is open. Hiroi asks for the camera the first time; without it, the page says so, with a button to allow it.

**🖼** on the camera, or **Open a picture** in the launcher icon's long-press menu, opens a picture from the phone the same way, as Text or Translate.

A photo or picture is fitted to the screen for OCR and the overlay, as a saved screen from another phone is. One bigger than the screen also keeps up to twice the screen's pixels (at most 4096 on a side), which the overlay draws while you pinch it bigger, so small text stays sharp instead of being enlarged.

With *Save photos and pictures opened in Hiroi* (on *Saved screens*, on at first), each one goes under [Saved screens](#saved-screens) once OCR has read it, if it found any text: named *Camera* or after its file, saved lossily (WebP, quality 90, since a photo saved losslessly takes megabytes). **Save** in the overlay saves it again in its place, with the text you corrected.

## OCR

Apps don't expose text inside images; at most they describe the picture (Instagram: 写真、…), which doesn't stop Hiroi from reading the text in it. So as soon as the overlay opens, Hiroi reads the screenshot it took on trigger with OCR, in the background. Japanese lines it finds in images are added as dashed boxes when it's done, usually within a second, with the recognized text drawn over the picture where it was found, looking like the text it was read from, as Google Lens draws a translation: the text is taken out of the picture and the picture filled in under it from around it (a photo or gradient stays one, blurred, rather than a flat box), and what was read is drawn in the text's colours, as big and as long as its lines, bold if it's bold, with its outline or shadow (a subtitle's), and turned as it is (a sign photographed at a slant). Hold a finger outside the boxes to see the picture without it. Lines of one block are one box, as an app's text is: a speech bubble's columns, read from right to left, and a paragraph's rows, so a sentence runs on from one line to the next. Hiroi puts lines together where their text is the same size (not furigana beside it), they're less than about a character apart, they start at the same place or are centred, and they're turned alike and in alike colours; bubbles and paragraphs further apart stay apart, and so do the items of a menu and a sign's lines in different colours. A row at a slant is read turned upright, as PaddleOCR's own pipeline does. The other boxes can be used meanwhile. If you tap an image before then, the word under your tap is looked up once its line arrives. Everything runs on the phone; the models are in the app, so it needs neither a network connection nor Play Services.

The OCR is [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR)'s PP-OCRv5 mobile models (one finds the lines, one reads them; Apache-2.0), run with [ONNX Runtime](https://onnxruntime.ai) (MIT). It finds a character standing alone (a picture's title 犇), knows rarer kanji (檸檬, 囁く, 齟齬), and reads text on busy backgrounds and vertical text well. Hiroi reads a column of vertical text as its glyphs, cut apart at the gaps between them and laid out as a line, so its small kana and punctuation stay (待って, not 待て), and each character's box is its glyph; ー and 〜, which stand on end in a column, are turned to lie as in a line. It doesn't read the kanji only Chinese has (not in JIS X 0213): where it would read 魉, it reads its next likeliest. A big glyph it finds in two parts is one line.

Hiroi used Google ML Kit's Japanese recognizer before. Compared on the same phone (the emulator) with five test pages and four saved screens (Instagram, Spotify, a note), PaddleOCR read 97% of their Japanese characters and ML Kit 89%, PaddleOCR in about half ML Kit's time there; ML Kit didn't see a lone character at all, misread the rarer kanji and was hit and miss with vertical text (manga), so it's gone. `PaddleOcrModelsTest` checks PaddleOCR on the pages and saved screens in `core/src/test/resources/`.

- Screenshots need the accessibility service. With only the assistant trigger, Hiroi uses the screenshot Android hands to assistants, if *Use screenshot* is on in the assistant settings.
- Apps that forbid screenshots (streaming, banking) give a black image, so there's nothing to read.
- The first scan after starting the app takes a moment while the models load.
- Text the app draws itself isn't read twice: a line lying on characters the app reported is dropped, even where OCR misreads it, and a tap there goes to the app's text.
- The app's boxes that don't say where their characters are, mostly what an app says to screen readers, are checked against what OCR read there. A box OCR read mostly the same text in (it misreads some characters) stays, moved to where the text is; if OCR read exactly its text, it also gets the line's characters, so a tap looks up the word under it. A box OCR read nothing like it in goes. This only applies with the accessibility service (the assistant's views never say where their characters are) and not to apps that forbid screenshots. Text that is on screen but that OCR can't read can be lost from such a box.
- Furigana aren't lines of their own: a line of kana right over kanji (or on their right, beside a column of vertical text) is dropped if the page gives those kanji that reading (a web page's `<ruby>`, such as Jitendex's *See also* links on an Anki card), or if it's at most about two thirds as tall (as wide, beside a column) as they are (furigana in a picture, over a line OCR read).
- A line the app has in pieces, without where their characters are (the assistant's view of a web page: *See also* and a link), isn't read twice either, if the pieces across it say its text between them.
- A line in Latin letters with one kana in it is a symbol misread (a list's ○ as る), and isn't added.
- The status and navigation bars aren't read: OCR takes their icons for characters.

**Manga with [mokuro](https://github.com/kha-white/mokuro):** in its web reader ([reader.mokuro.app](https://reader.mokuro.app)), turn on *Always show OCR*. Its text is then on the page, so Hiroi takes it from the browser rather than reading the pictures: mokuro's text, with each character where it is. The browser reports a speech bubble's lines one by one; Hiroi joins the lines of a block that read on from each other into one box, so a sentence runs on from one line to the next. The reader puts each line where mokuro found it in the picture, and a scan's columns can be nearly a character apart: those of one block are joined up to a character and a half apart. With *Always show OCR* off, the text isn't on the page, and Hiroi reads the pictures with OCR, a bubble's columns as one box. `core/src/test/resources/captures/` has a page of manga drawn for the tests, read by mokuro, in the reader both ways.

**Licensing:** PaddleOCR's models and ONNX Runtime are open source, and so is the translation: Firefox's models (MPL-2.0, downloaded from Mozilla, not in the APK) run with slimt (GPL-2.0-or-later), SentencePiece and ruy (Apache-2.0). LFM2's model (LFM Open License v1.0, free unless the user's yearly revenue is 10 million dollars or more) is in the APK unless it's built with `--no-lfm2`, and runs with llama.cpp (MIT); keep that license in mind before passing such an APK on. ML Kit (the kanji writing page's handwriting) is closed source (Google APIs Terms of Service), while Hiroi is GPL-3.0 and contains Yomitan's GPL code. Publishing this source code is fine, and so is building the app for yourself. Distributing built APKs, which bundle ML Kit, would conflict with the GPL; a distributable build would need the handwriting without ML Kit, or ML Kit in a separate companion app.

**The translation's C++** (slimt, SentencePiece, ruy, llama.cpp) isn't in this repository either: the `nativeSources` task in `app/build.gradle.kts` downloads it from GitHub at fixed commits, checks its SHA-256 and keeps it in Gradle's cache, and the NDK builds it with `app/src/main/cpp/`. Firefox's models are downloaded by the app, from Mozilla; LFM2's model by the build (unless `--no-lfm2`), from Hugging Face at a fixed revision, checked against its SHA-256 and kept in Gradle's cache (the `Lfm2Asset` task).

**The models** aren't in this repository: the build downloads them from Hugging Face ([det](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx), [rec](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx)) at fixed revisions, checks their SHA-256 and keeps them in Gradle's cache (the `ocrModels` task in `build.gradle.kts`), so only the first build needs the network for them. They go in the APK (about 21 MB), and `core`'s tests use them.

## Saved screens

The overlay's **Save** icon (tap the round button in the corner for its icons) keeps the screen as Hiroi captured it: the screenshot, the boxes from the app with their characters' positions, the boxes OCR found (it waits for OCR to finish), and what the app showed about where its text is from (title, address, pictures, playback time). It also keeps the windows and views the app's boxes were read from, so they can be read again. Saved, the icon shows a tick: tap it again, or **Undo** in the bar that shows for a few seconds, to remove the saved screen. *Saved screens* on the main screen lists them. Tapping one opens the overlay on it again over the screenshot: Hiroi reads the app's views as it reads screens now, and OCR the screenshot, so a change to either shows (**Stats** says when the app's boxes are more or fewer than when it was saved). Long-press for the boxes exactly as they were saved. *Compare* among the round button's icons outlines what differs from when it was saved: boxes gone since dashed in red, new ones in green, those read differently in orange; **Stats** counts them, for the app's boxes and OCR's, and lists their texts. Lookups, cards, marks and the translation work as they did. Boxes corrected with ✎ before saving are corrected again wherever they are read the same as then; *Compare* compares the text as read. A screen saved on a phone held the other way, or on another phone, is scaled to fit.

Photos taken with Hiroi's camera and pictures opened in it are saved here by themselves (*Save photos and pictures opened in Hiroi*, on at first), as [Camera and pictures](#camera-and-pictures) says.

With *Keep the last 5 screens the overlay opens on* (at the bottom of *Saved screens*, off by default), every screen the overlay opens on goes under *Recent* there once OCR is done, the oldest of the five making way, so a screen where something went wrong can still be saved afterwards: *Keep* moves it to the saved ones. Turning it off deletes them.

Ticked screens can be exported: one as its own file, several as a zip of them. *Import…* takes either, several files at once. A saved screen is a zip, named after when it was saved and the app (`…_Kindle.hiroi.zip`), with:
- `capture.json`: the format's version, the Hiroi version (`{hiroi-version}`'s), when it was saved, the app, how it was captured (accessibility service or assistant), which OCR read it, the screen's size and the phone
- `blocks.json`: the boxes, each with its text, where it is, its characters' positions if known, and whether OCR found it
- `source.json`: the title, address, pictures and playback time, and the areas left out (Android's accessibility button; the status and navigation bars, for OCR)
- `tree.json`: every window and its views as the accessibility service captured them: class, ID, text, description, state, where it is, whether it's visible, editable, clickable or a hint, where its characters are, and the views in it. Not for screens captured with the assistant.
- `screenshot.webp` (lossless; lossy for a photo or picture opened in Hiroi) and `thumbnail.jpg`

That makes them good for bug reports, and for checking a change to the capture or OCR on the same screen again. Reading the views is plain Kotlin in `core` (`ScreenTextReader`), so a saved screen put into `core/src/test/resources/captures/` becomes a test: `SavedScreenFixturesTest` checks that Hiroi still reads its views into the boxes it saved, and `SavedScreenOcrTest` (instrumented, `scripts/emulator.sh ocr-test`) that the OCR it was saved with still reads its screenshot into the lines it saved. They hold everything that was on screen, so look at one before you share it.

## Anki

Under *Anki* in the app, pick a deck and the field that holds the word. Lookups then show **✓ in Anki** or **not in Anki** for each headword; with [marks](#marking-the-words-you-have), a word they know shows its rule instead, **✓ Mature**. A field matches if its text is the word, ignoring HTML and furigana such as `使う[つかう]`.

Hiroi talks to [AnkiConnect](https://foosoft.net/projects/anki-connect/):
- **On the phone:** AnkiDroid plus [AnkiConnect Android](https://github.com/KamWithK/AnkiconnectAndroid), with its service started. It listens on `http://127.0.0.1:8765`, Hiroi's default.
- **Desktop Anki** with the AnkiConnect add-on: enter its address, e.g. `http://192.168.0.20:8765`. On that machine, set `"webBindAddress": "0.0.0.0"` in AnkiConnect's config. Also set an `apiKey` and enter it in Hiroi, because anyone on the network can then reach your Anki.

### Making cards

With a card format set up under *Anki → Cards*, every result in the overlay and on the search page gets a **＋ Anki** button that adds a note, the way Yomitan's button does. A card format works like Yomitan's: a deck, a note type, and a value per field with markers such as `{expression}` or `{glossary}`. *Fields…* edits them, the fields listed in alphabetical order. Under each field are the markers its name suggests (a field called Glossary gets `{glossary}`, `{glossary-brief}`, `{glossary-first}`… and each dictionary's), and a tap puts one in, in place of the field's marker if it has just one. The field's **{…}** menu lists all the markers by group (word, meaning, kanji, pronunciation, frequency, sentence, pictures, example sentences, your own), with a search box and a line on what each one is, and shows what each gives for a test word from your dictionaries: Yomitan's standard markers, Hiroi's own (below), one pair per dictionary (`{single-glossary-jitendex}`, `{single-frequency-number-jpdb}`), and those your own templates add. **Fill in for a test word** shows every field filled in, under it, as a card would get it (without audio and pictures). ✕ clears a field. **Import from Yomitan settings…** takes a format from a Yomitan settings export (*Yomitan → Settings → Backup → Export settings*), together with that profile's Anki card templates and its compact glossary and tag settings; with several profiles, you pick one. Otherwise, choose a note type and Hiroi suggests field values from the field names.

Hiroi's own markers, which Yomitan doesn't have:
- `{sentence-translation}`: the card's sentence translated (see [Translation](#translation)).
- `{kanji-meanings}` and `{kanji-readings}`: a line per kanji of the word, such as *食: eat, food* or *食: On ショク、ジキ · Kun く.う、た.べる*, from the first kanji dictionary that has them. A dictionary like JPDB Kanji, which lists words with the kanji in place of meanings and only readings in words, has no meanings, and its readings (*損: Readings そん(68%)、そこ(29%)*) only if no dictionary has on and kun readings.
- `{kanji-parts}`: what each kanji of the word is built from, such as *働: 亻(人) + 動* (see [Kanji parts](#kanji-parts)); no kanji dictionary needed.
- `{kanji-glossary}`: the kanji of the word, a box for each: every kanji dictionary's meanings, readings, strokes, grade and so on, each dictionary on its own, then the frequency lists' ranks, its parts and the kanji built with it. It's styled inline, so it looks the same without changes to the note type's styling. Each item says what it is, for a note type's script to combine the dictionaries (as the results' kanji cards do) or lay them out as it likes: its class (`kanji-meaning`, `kanji-reading`, `kanji-number`, `kanji-word`, `kanji-note`, `kanji-frequency`), and a reading its `data-kind` (`on`, `kun`, or `usage` for a reading in words), `data-key` (the reading in hiragana without okurigana, the same in any dictionary: そこ for そこ.なう) and `data-share` (its share of words in percent), a number its `data-stat` (`strokes`, `grade`…).
- `{kanji-strokes}`: each kanji of the word drawn stroke by stroke, with the strokes numbered (see [Stroke order and kanji trees](#kanji-strokes)), side by side; no kanji dictionary needed. `{kanji-tree}`: the tree of each kanji's parts, as the **Strokes ▸** row shows it, for the kanji that have parts. Both are SVG drawn in the card's text colour (the numbers, lines and circles fainter), so they suit light and dark card themes as they are. They don't move or react to taps, but each drawing says which kanji it is (`data-character`), for a note type's script to put it with that kanji's card from `{kanji-glossary}`, and the tree's parts say what they are: the class `tree-node`, `data-strokes` (their strokes, numbered from 1, matching the `stroke` paths of `{kanji-strokes}`) and `data-kanji` (the kanji to look them up as); the kanji itself has `data-root`.
- `{marked-glossary}`: only the definitions you marked in the results, filled as Yomitan fills `{glossary}`, so with the same tags, dictionary names and styles; empty if you marked none. A tap on a definition's number (or just left of it) marks it, and a tap beside a list item in a definition marks only that item: Jitendex has one definition per word with all its senses in it, so a tap on ② marks that sense, which keeps its part-of-speech tags, examples and references but not the other senses or the forms table. Tap again to unmark. A marked definition or sense has a tinted background and a bold number. `{marked-glossary-brief}`, `{marked-glossary-no-dictionary}`, `{marked-glossary-plain}` and `{marked-glossary-plain-no-dictionary}` are the same for Yomitan's `{glossary-brief}` and the rest. In a field of its own, a note type can show it first: Lapis shows *SelectionText* in place of the main definition, so a field named like it gets `{marked-glossary}` suggested.
- `{comment}`: your comment on the word (written with ✎ in the results, see *Comments* under [Dictionaries](#dictionaries)), its line breaks kept; empty without one. A field named *Comment*, *Notes* or *Memo* gets it suggested.
- `{hint}`: a hint written for this one card as you add it (long-press **＋ Anki**, **More**), such as what the word means in this sentence; empty without one. Unlike the comment, which is the word's and goes on all its cards, it's this card's. A field named *Hint* gets it suggested, and one that was empty before gets it.
- `{conjugation-description}`: the inflections from the dictionary form to the text, each with what it means, as tapping one in the results shows.
- `{conjugations}`: the word's conjugation table, as the **Conjugations ▸** row shows it (see [Conjugations](#conjugations)), with only the rows chosen under *Anki → Cards → Conjugations on cards*: by default the forms where the word changes, as the rest is made from them (a verb's present with ない and ます, past, て-form, volitional and potential; an い-adjective's present, past, て-form and adverb; a な-adjective's none), a verb's own honorific and humble words (召し上がる, not the guessed お〜になる) and its intransitive or transitive partner (`<div class="verb-pair">`, above the table). Any row of the results' tables can be chosen, the more forms included (after the others), and *Default* puts these back. The form looked up is in bold; each row's name has what it's for as its tooltip (`title`). Empty for a word that doesn't conjugate or has none of the rows chosen. A word with two (心配) has both, each under a `<div class="conjugation-kind">` saying what it's for. It's a `<table class="conjugation-table">` styled inline (the row names and polite forms fainter), in the card's colours; its `data-kind` says what kind of word it is, each form is a `div` of the class `plain` or `polite`, and the one looked up is `<b class="looked-up">`.
- `{text-block}`: the text the word was looked up in: the box tapped (with the boxes joined to it) or all of them; on the search page, what was searched. `{sentence}` is cut out as Yomitan cuts it (at 。！？… and line breaks, and at quotes 「」 it doesn't hold whole), which can split a speech bubble or subtitle; a sentence split over boxes needs them joined first (long-press). Long-press **＋ Anki** to choose the card's sentence yourself: a dialog shows the sentence with the word in bold, to cut shorter, correct (an OCR mistake) or replace with the box's whole text (**Whole text**), and **Add card** makes the card with it. It goes into `{sentence}`, `{cloze-prefix}`, `{cloze-body}`, `{cloze-suffix}`, `{sentence-furigana}` and `{sentence-translation}`; the word itself has to stay as it is. **Add without a sentence** makes the card right away with none: those markers are empty. **More ▾** below it has more to change for that card (see *Changing a card as you add it*). *Results → Sentence parsing* has Yomitan's options for that: how many characters around the word are looked at (200), whether sentences end at the termination characters and line breaks, one of them or neither, and the termination characters themselves, each on or off and part of the sentence before or after it, with quote pairs among them. They apply to Share's and the translation's *Sentence* too.
- `{text-block-prefix}` and `{text-block-suffix}`: that text before and after the word, as Yomitan's `{cloze-prefix}` and `{cloze-suffix}` are the sentence before and after it (`{cloze-body}` is the word as it's written there), e.g. `{text-block-prefix}<b>{cloze-body}</b>{text-block-suffix}`.
- `{local-time}`: when the card was made, by the phone's clock, such as *2026-11-26 17:30*. (Anki keeps when each note was added anyway; this is for showing it on the card.)
- `{hiroi-version}`: the version of Hiroi that made the card and the commit it was built from, as *About* shows them, such as *1.0.0 (7e3b759)*. Cards made in Yomitan leave the field empty, so with it in a field named *Hiroi*, the search `Hiroi:_*` in Anki's browser finds the cards Hiroi made, and `Hiroi:` those it didn't.
- `{frequency-sort-rank}`: the word's number in the frequency dictionary results are sorted by (*Results → Result sorting*), for sorting notes in Anki whichever dictionary that is.
- `{screenshot-region}`: the screenshot cut to the box the panel's text is from (around the boxes joined to it), with a small margin (with *All*, the whole screen); `{screenshot}` is always the whole screen, so a card can have both.
- `{screenshot-box}`: where the box the panel's text is from is in `{screenshot}`, as CSS in percent of the screenshot, such as `left: 4.17%; top: 61.5%; width: 91.67%; height: 6.25%;` (empty with *All*, or without a screenshot). It's for outlining the box on the screenshot, whatever size the card shows it at: with it in a field called *ScreenshotBox*, `<div style="position: relative; display: inline-block;">{{Picture}}<div style="position: absolute; {{ScreenshotBox}} border: 2px solid red; box-sizing: border-box;"></div></div>`, where *Picture* has `{screenshot}` (and the note type's CSS doesn't give the image a margin). `{screenshot-picture-box}` is the same for `{screenshot-picture}`: where the box is on the picture the text is on (on the whole screenshot when it's not on one).
- `{screenshot-picture}`: the picture the text is on, cut out of the screenshot: the manga page in a reader or browser, or a panel if the app shows panels as pictures of their own. That's the smallest image (as the app reports its images) around the middle of the box; with *All*, the biggest image on screen. Text that isn't on a picture, such as a manga page drawn on a canvas, gets the whole screenshot.
- `{playback-time}`: where a video was when the overlay opened, as its player shows it, such as *12:34*. Hiroi reads it from the player's controls: ExoPlayer's and VLC's elapsed time (most video apps use ExoPlayer), a seek bar that says its position (Chrome's video player), or text such as *12:34 / 23:40*. Players hide their controls while playing, so show them before opening the overlay; without them it's empty.
- `{section-url}`: a link to the section of the web page the word is in, as `{url}` is a link to the page: the page's address with the id of the heading the text is under (*https://ja.wikipedia.org/wiki/江戸時代#沿革*, with the id encoded as browsers share it), so it opens there. That's the last heading before the text, also when it's scrolled off screen above it, if the page gave it an id, as Wikipedia does (Aozora Bunko's don't have one Chrome passes on). Without one, it's the page's address; outside a browser, empty. `{section-url-plain}` is just the address.
- `{link-url}`: a link to where the web page's link the word is in goes, such as the Wikipedia article a word in another article links to; empty if the word isn't in a link. `{link-url-plain}` is just the address.

#### Changing a card as you add it

Long-press **＋ Anki** and tap **More ▾** under the sentence for what else that one card can have (More stays open next time if you leave it open):
- **Translation**: the sentence translated as the dialog opens (and again when you change the sentence), to correct; the card takes it as it is. Without a field with `{sentence-translation}`, it isn't there.
- **Hint**: for `{hint}` (above); not there without a field that has it.
- **Picture**: what every screenshot marker gets: each its own as the card format says, or all the whole screen, the box, the picture the text is on (the whole screen if there's none), or nothing.
- **Tags**: a button for each of the card format's tag buttons, which adds that tag; **+** adds others. They start as *nsfw* (jp-mining-note blurs the picture of a card with it), *blur* (for a note type that blurs on it), *spoiler*, *grammar*, *check* (something to check later: the OCR, the reading) and *name*. The card format's own tags are always added.
- **Deck**: another deck for this card.
- **Fields**: a box for each field chosen; what you write replaces what the card format puts there, and an empty box leaves it. A field that's on or off, such as Lapis's *IsSentenceCard* or *ShowFurigana* (`Is…` or `Show…`), is a checkbox.

*Anki → Cards* sets this for each card format: the tag buttons (next to the tags), and **Long-press ＋ Anki: … things to change**, a list to check what More has and in which order (those checked first). Until it's changed, More has the translation, the hint and the picture where a field has them, the tags, and the fields the card format leaves empty, but for the first field, on-or-off fields and fields for audio or pictures; *Default* goes back to that. Overwriting a duplicate note changes its fields by their overwrite modes, these too, but keeps its deck and tags.

#### Example sentences

A card can also have an example sentence with the word: another sentence than the one you looked it up in, from a sentence collection, with its audio. Each source has its own markers, so a card can have both:

| | Tatoeba | Immersion Kit | The first that has one |
|---|---|---|---|
| The sentence, with the word in bold | `{tatoeba-sentence}` | `{immersion-kit-sentence}` | `{example-sentence}` |
| With furigana, in Anki's format (` 食[た]べる`) | `{tatoeba-sentence-furigana}` | `{immersion-kit-sentence-furigana}` | `{example-sentence-furigana}` |
| Its English translation | `{tatoeba-sentence-translation}` | `{immersion-kit-sentence-translation}` | `{example-sentence-translation}` |
| Its audio | `{tatoeba-sentence-audio}` | `{immersion-kit-sentence-audio}` | `{example-sentence-audio}` |
| A screenshot of the scene | | `{immersion-kit-sentence-image}` | `{example-sentence-image}` |
| Where it's from, and its licenses | `{tatoeba-sentence-source}` | `{immersion-kit-sentence-source}` | `{example-sentence-source}` |

- **[Tatoeba](https://tatoeba.org)**: sentences people wrote and translated, and recordings of them, under Creative Commons licenses. Hiroi takes the shortest sentence with the word and an English translation that has a recording it may use, else the shortest with such a recording but no English translation (its translation field stays empty), else the shortest without one (its audio field stays empty). Some recordings Tatoeba keeps to itself (it won't send them), and its search can't leave those out, so a word can have recorded sentences and still no audio: 損なう's two are such. Tatoeba finds inflected forms too; the word is in bold where it's in the sentence as the dictionary writes it. Most of its Japanese recordings are licensed for non-commercial use only (CC BY-NC), which a deck of your own is; `{tatoeba-sentence-source}` names who wrote and recorded it, under which licenses, as CC BY asks.
- **[Immersion Kit](https://www.immersionkit.com)**: lines from anime, dramas and games, each with its audio and a screenshot. Hiroi takes the shortest line with the word, inflected forms included (in bold as they are, without the brackets and punctuation Immersion Kit's match can take in). The clips are from copyrighted shows, for studying on your own. Its search sends all its examples of a word at once, a few hundred KB.
- `{example-sentence}` and the rest of its column take the first source that has an example, in the order under *Anki → Cards → Example sentences* (Tatoeba first by default). All of a column comes from the same example, so a sentence and its audio belong together.
- **Several examples in one field**: `{tatoeba-sentences}`, `{immersion-kit-sentences}` and `{example-sentences}` (each source's, in that order) put the first examples of a source in a field, 2 of each by default (*Anki → Cards → Examples per source in a list*, 1 to 5), the best first as above: Tatoeba's with a recording before those without. Each is a box (`<div class="hiroi-example" data-source="tatoeba">`) with Immersion Kit's screenshot (`hiroi-example-image`), the sentence (`hiroi-example-sentence`: with its furigana as ruby where there is some, else with the word in bold, then the sentence with the word in bold in a `<template class="hiroi-example-plain">` for a script to mark it, then its audio), the translation (`hiroi-example-translation`) and where it's from (`hiroi-example-source`). Anki plays each sentence's audio on its own button; with the back's audio played automatically, it plays them all.

**Tatoeba's sentences on the phone** (*Anki → Cards → Keep Tatoeba's sentences on the phone*, on by default): about 148,000 Japanese sentences with an English translation, the [Tanaka Corpus](https://www.edrdg.org/wiki/index.php/Tanaka_Corpus) as the EDRDG keeps it up to date from Tatoeba every week (`examples.utf`), with Tatoeba's furigana for them and its list of recordings. Hiroi downloads them by itself over Wi-Fi (or mobile data, with *Download now*), 14 MB from the EDRDG and Tatoeba, makes them into one file of 28 MB, and downloads them again when they're a month old. Tatoeba's examples, in the results and on cards, then come from the phone: right away and offline (only a recording is still downloaded, for 🔊 or a card), without asking Tatoeba's website, which is asked only for a word the phone has no sentence of. They're found by the corpus's own index of each sentence's words, which gives each word as the dictionaries write it, its reading where it's needed and the form the sentence has, so 生 read なま and read せい have their own sentences, and する finds the sentences with した (為る). For a card, the best are those with a recording that may be used, then those the corpus marks as checked, the shortest first. The setting's line says how many sentences there are and when they were made; turned off, the file is deleted. `{tatoeba-sentence-source}` then names the sentence (CC BY 2.0 FR, as Tatoeba's are) and its recording's maker and license; the corpus doesn't say who wrote each sentence, the sentence's page on Tatoeba does.

In the results, each word shows its example sentences under its definitions once it has been on screen for a moment: Hiroi asks the example sources (those under *Anki → Cards → Example sentences*) and shows Immersion Kit's first example, with its furigana, translation, 🔊 for its recording and a thumbnail of its scene (tap it to see it whole, tap again to close it). **More examples (n)** shows the next one, the sources taking turns in their order, up to 10 of each; without an Immersion Kit example, they're all behind **Examples (n)**. A source that has none or can't be reached is left out, and a word with none from any source shows nothing. Each word is asked once (results scrolled past quickly aren't), and the last 50 are remembered. Tap a word in an example to look it up, as in a definition.

With Tatoeba's sentences on the phone, its examples are all of them instead, behind **Tatoeba: 370 sentences** (for 十分), in groups by the particle right after the word, as Akebi groups them by the one before it: 〜な 25.4%, 〜に 22.7%, 〜だ 3.0%… and *Other* (none of those) last, each with how many sentences it has and its share. **Particle before** switches to the groups by the particle right before the word (が〜, は〜, を〜), Akebi's. The particles are は が を に で と の も へ や か から まで より など って だけ しか ばかり ね よ な and the copula だ です, where the corpus's index has them next to the word (or as part of its form there, 十分に). Each group shows its first two sentences, the checked ones first, then the shortest; **More (n)** adds ten more. The word is in bold, in the sentences with furigana too.

The word is searched in its dictionary form (食べる, not 食べなかった), only when a field has one of these markers, and once per card. Audio and screenshots are stored in Anki with the card, named after the source and the example (`hiroi_tatoeba_3699447.mp3`). If a source has no example of the word or can't be reached, its fields stay empty and Hiroi says why.

#### Templates

Fields are filled by **Yomitan's own code**: its `AnkiNoteBuilder`, its Handlebars template renderer with all its helpers (`furigana`, `regexReplace`, `formatGlossary`, `pronunciation`, `set`/`get`, …), and its default Anki card templates. Each `{marker}` is the template of that name (`{{#*inline "expression"}}…{{/inline}}`), so fields come out exactly as Yomitan fills them, and so does anything built on them: JP Mining Note's `{jpmn-*}` markers, the pitch graphs, `{phonetic-transcriptions}`, Lapis's fields, or markers of your own.

*Anki card templates…* is Yomitan's templates page:
- the template text, saved as you leave the page, and **Reset to Yomitan's default**;
- a **test**: a text to look up and a field value with markers, filled for the first word in the text, with the templates' errors;
- **Compact glossaries** (Yomitan's *Compact Popup and Anki* layout) and **Compact tags** (which also applies to the results, as in Yomitan).

**Dictionary styles once in the note type** (*Cards*, off by default): Yomitan's templates copy each dictionary's whole stylesheet into every glossary field, tens of KB per card. That can push a collection over AnkiWeb's 300 MB limit. With this on, Hiroi takes the rules limited to one dictionary (every selector has `[data-dictionary="…"]`) out of new cards and keeps the latest stylesheet of each dictionary in the app. Other rules, such as Yomitan's compact glossary rules, stay in the card. This is what the [anki-yomitan-css-dedup](https://github.com/kvth/anki-yomitan-css-dedup) add-on does for existing notes, ported to Kotlin. **Note type CSS…** shows the stylesheets in the add-on's section format, to copy or share. Paste that at the end of the note type's Styling (Anki: *Note types → Cards → Styling*), replacing the section between the same `BEGIN`/`END` lines if it's there; the add-on uses the same section. Hiroi says when a new card brought a new or changed stylesheet, so the section needs copying again. Until it's pasted, new cards show without the dictionaries' styles. Hiroi can't write the Styling itself: AnkiConnect Android has no action for it.

A marker the templates don't define comes out as `{marker-render-error}`, as in Yomitan. *Cards* lists such markers, and adding a card says which templates failed.

Hiroi gives the templates what Yomitan's translator would: the dictionary entry with its headword, inflections, definitions (the dictionaries' structured content as is), tags from the dictionaries' tag banks, frequencies and pitch accents, and the note context:
- the sentence;
- the document title: a browser page's title, else the title in the app's top bar (a book, an episode) or its window's, else the app's name;
- the url: the address of the page the text is from. When Hiroi is opened as the assistant, Chrome (and other browsers that do) give Hiroi the page's address; otherwise Hiroi reads the browser's address bar (Chrome and the browsers built on it, Firefox and its forks, Samsung Internet, Opera, DuckDuckGo) and puts back what the bar leaves out: the `https://` (or `http://`), and the `www.` Chrome hides (*aozora.gr.jp* for *www.aozora.gr.jp*), as the page's own links and images say. Outside a browser it's empty. Dictionaries imported before tag banks were supported need importing again to get their tag categories and notes. Media go through the same two passes as in Yomitan: the first rendering tells which ones the fields need, then Hiroi provides them and the fields are rendered again:
- `{audio}`: word audio from JapanesePod101, Yomitan's default source;
- `{screenshot}`: the screen when the overlay opened, without the overlay. *Cards* has Yomitan's screenshot options, PNG or JPEG with its quality, and Hiroi's own: WebP, lossy with the same quality (the default) or lossless, which AnkiDroid, Anki on the desktop, AnkiMobile and AnkiWeb all show and which is smaller than JPEG or PNG. Importing from Yomitan takes its JPEG and quality, but keeps WebP for its PNG, Yomitan's default. For just the box, use `{screenshot-region}`. Cards from the search page have none;
- `{clipboard-text}`: the clipboard;
- `{popup-selection-text}`: the text you selected in the panel, empty if you didn't select any (the looked-up word, which a lookup selects, doesn't count);
- `{sentence-furigana}` (and `{sentence-furigana-plain}`): the sentence parsed into words as on the search page, as Yomitan's scanning parser does it, so it's only as good as your dictionaries. Where a web page wrote furigana over the text (`<ruby>`, as Aozora Bunko and NHK News Web Easy do), the sentence has the page's readings instead, which the overlay shows too.

`{clipboard-image}` isn't in the field menu: Hiroi doesn't read images from the clipboard, so in card formats from Yomitan it stays empty. Images in a glossary are stored in Anki, as Yomitan stores them, so `{glossary}` shows them on the card.

The templates run in a WebView of their own, without network or file access. `scripts/update-yomitan-anki.mjs` bundles Yomitan's code for it (`app/src/main/assets/yomitan/`) from a Yomitan release:

```bash
podman run --rm -v "$PWD":/work:Z -w /work docker.io/library/node:24-slim node scripts/update-yomitan-anki.mjs 26.11.2.0
```

**Duplicates** are detected as in Yomitan. A duplicate is a note with the same first field. When the results show, Hiroi asks Anki which of them would be duplicates, with `canAddNotes` for all at once and then `findNotes` for the duplicates. Their **＋ Anki** button then says what tapping it would do, depending on *Cards → If there is one*:

- **add another note**, Yomitan's default: the button reads *＋ Anki again*.
- **don't add a note**: the button reads *Already in Anki* and is disabled.
- **overwrite the existing note**: the button reads *Overwrite*. Each field is updated by its overwrite mode, chosen under *Field templates…*, with Yomitan's modes:
  - *Fill if empty* (the default): the new value only where the field is empty;
  - *Overwrite if available*: the new value unless it's empty;
  - *Overwrite*: always the new value;
  - *Append*, *Prepend*;
  - *Skip*: keep the old value.

  Fields that would stay the same aren't sent.

**Replace a note not studied yet** (on by default) changes that while the duplicates' cards are all still new (`-is:new` finds none of them): the button reads *Replace*, whatever *If there is one* says (but *overwrite*, which overwrites anyway). The card then takes the note's place: each field gets the new value unless it's empty, as *Overwrite if available* does, and the note keeps its deck, tags and cards. Anki is asked again as the card is made, and a note studied in the meantime isn't replaced.

Either way, *Open in Anki* opens the existing notes, with their number when there are several. *Look in* sets where to search for duplicates: the whole collection, the card format's deck, or its top deck with all subdecks. *Count notes of every note type* also counts notes of other note types. All of these are imported from Yomitan settings too, including each field's overwrite mode.

Words that already have a note (with the Anki check set up), and words you just added, get an **Open in Anki** button. On the phone it opens AnkiDroid's card browser on those notes. Switch that browser to *All decks* once, because AnkiDroid's link only searches the deck it last showed. With desktop Anki, AnkiConnect's `guiBrowse` opens the browser on the computer.

Hiroi uses only actions AnkiConnect Android supports: `deckNames`, `modelNames`, `modelFieldNames`, `findNotes`, `notesInfo`, `canAddNotes`, `addNote`, `updateNoteFields`, `storeMediaFile` and, for desktop Anki, `guiBrowse` and `notesModTime`. Requests go to Anki one at a time.

### Marking the words you have

Like [AnkiMark](https://github.com/kvth/ankimark) does on web pages, Hiroi can mark the words you have notes for in Anki, in the boxes over the app and in the panel. *Anki → Marks…* has the same settings as AnkiMark:

- **Rules**: each an Anki search plus a colour. A word gets the colour of the first enabled rule (top to bottom) that one of its notes matches. The defaults: Leech `prop:lapses>=8` (off), Mature `prop:ivl>=21`, Learning `-is:new`, New `is:new`. Add, reorder, recolour and switch rules off, add one of the examples (`is:due`, `rated:7:1`, `prop:r<0.8`, …), and **Check searches** shows each rule's number of notes or what's wrong with its search.
- **Base filter**, put in front of every rule: usually your deck (*Use a deck…*). Until you set one, it's the deck chosen for lookups.
- **Fields** holding the word (none: each note's first field), and a **field script**: JavaScript that gets the note and returns more words, e.g. the other spellings Yomitan's dictionaries list as "forms" in the Glossary field (the example). It runs in a WebView of its own without network access; **Test** shows the words of a few notes.
- **Display**: background (with its strength) or underline; conjugated forms (食べなかった → 食べる, with Yomitan's deinflection rules, as for lookups); kana words in either script (ゴミ ↔ ごみ); the shortest kana-only words to mark.
- **On / off**: everywhere, or off for single apps (*Apps it's off in…*). In the overlay, **Marks** (among the round button's icons) has both switches, for the app the text came from, and *Sync now*. Its *On the screen* says which boxes over the screen show their marks: *In every box*, *Not in OCR's boxes* (so the text OCR read shows as it's drawn over the picture) or *Only in the box tapped*. The box you tap shows its own either way, and the panel always does.
- **Syncing**: when the overlay opens and the last sync is older than 1, 5, 15 or 60 minutes, or only on *Sync now*. Meanwhile the overlay uses the last sync's words. A sync reads only notes that are new or edited since the last one (`notesModTime`; AnkiConnect Android lacks it, so there only new notes, plus everything once a day). The rule searches run every time, since cards change state with every review.
- **Words you keep looking up** (Hiroi's own, off by default): words you looked up on at least 3 screens (2 to 20) that have no note in Anki and no card added with Hiroi get a colour of their own, pink by default. They're words you keep meeting and may want a card for (see [Lookups](#lookups)). This works without Anki too; with Anki, "no note" means none of the last sync's words, in either kana for a kana word. The mark appears as soon as the lookup that crosses the line is done, and goes once a card is added for the word.
- **Backup**: export and import the settings as JSON. The files are compatible with AnkiMark's in both directions; the sites AnkiMark is off for and the apps Hiroi is off for stay with each, and so do the looked-up mark's settings (AnkiMark ignores them).

Matching works as in AnkiMark: fields are cleaned of HTML, furigana, cloze markers and `(する)`-style parts, lists like `食べる、喰べる` are split, and the longest known word at each position wins. Before a box is tapped, the round button in the corner shows how much of the screen's Japanese text is marked, in characters; its **Stats** icon also shows how many different words that is (`42% marked · 30 words`), then a line per rule with a square in its colour, its name, its words and its share (`■ Mature  12 words · 20%`), as AnkiMark's popup does, and how many words on screen are marked as looked up often (`■ 5 looked up`; they don't count as marked). A word counts once however often it's on screen, and by note, so 食べる and 食べた are one word. Boxes whose app doesn't report character positions are only marked in the panel.

In the results, a word whose note a rule matches says so in its Anki tag, in the rule's colour: **✓ Mature** in place of **✓ in Anki** (a long name is cut short). It's from the last sync, so it shows without waiting for Anki, and also without the Anki check set up. Tapped, it shows the rule's search and, when the note is written in the other kana (ゴミ for ごみ), the note's spelling.

### Furigana and words on screen

The overlay puts furigana over the kanji of the text on screen, and the panel over its text: by default over the words you don't have in Anki (all of them if marking is off or hasn't synced), so the screen stays readable. In the overlay, **Furigana** (among the round button's icons) switches between *Over the words not in Anki*, *Over all words* and *Off*, and **Split into words** puts a bracket under each word (└──┘, left of a column of vertical text), so where words start and end shows. The brackets are in the furigana's dark ink with a light outline, not in a colour, so they aren't taken for marks; in the panel they're in the text's colour, in room of their own under each line, below a mark's underline. A word broken over two lines is open at the break. Both are kept per profile and apply right away, to the screen and the panel.

- The text is split into words as the dictionaries split it for `{sentence-furigana}` (the longest word at each place), a box after the other once the overlay opens, so a tap's lookup doesn't wait for all of them. The readings go over each word's kanji only (食 of 食べた), in dark ink with a light outline, so they read over any picture; over vertical text (manga) they go on its right, top to bottom.
- Where the page has furigana of its own (a web page's `<ruby>`), it shows them already, and the overlay adds none; the panel shows the page's.
- Only boxes that say where their characters are get them: with the accessibility service, and the lines OCR reads. With only the assistant there are none.
- The readings are the dictionaries' guess for the word as it's split, so a word read more than one way (日, 何, 方) can get the wrong one; a reading covers part of the line above where lines are close together.

## Lookups

Hiroi counts how often you look up each word, and the cards you add. A word counts once per screen, in its dictionary form (the first result: 食べなかった counts as 食べる). Looking it up again on the same screen doesn't count again, and neither do lookups from a definition, searches on the search page, or the words a finger slides over before stopping on one. Cards are those added with ＋ Anki, in the overlay and on the search page; overwriting a note doesn't count.

- The results tag a word looked up more than once: **4×**. Tap it for when it was first looked up.
- *Lookups* on the main screen shows the lookups, the different words and the cards for today, the last 7 days, the last 30 days and in all. Under that are the words, most looked up first (or the latest first), each with how often and when it was last looked up and whether it's in Anki. *Only those not in Anki* leaves out the ones in Anki and those you added a card for. Tap a word to search it. *Clear history* forgets everything; the cards stay in Anki.
- [Marks](#marking-the-words-you-have) can colour the words you keep looking up that aren't in Anki (*Words you keep looking up*, off by default).

Hiroi only sees the words you open the overlay on, not everything you read, so it doesn't count characters read or reading speed. The history is in `files/lookups.tsv` on the phone, one line per lookup or card. All profiles share it, and it isn't part of the settings file.

## Profiles

*Profiles* in the app works like Yomitan's profiles: each profile has its own copy of every setting, and the dictionaries are shared. That covers the dictionaries' order and switches and their per-dictionary options, sorting and grouping, audio, translation, Anki and card formats, marks with their synced words, share targets, freezing the screen, pausing videos and romaji search. A game can then use other dictionaries, a simpler card format or another deck than your reading apps, and a video player can leave the screen live while other apps freeze it.

- **Which profile a lookup uses**: Yomitan picks one by the page's address; Hiroi picks one by the app the overlay is over. *Apps…* in a profile's menu lists the apps that use it, and each app can be in one profile at most. Its list has each app's icon and a search box, and starts with the apps ticked, then those Hiroi was opened over lately, which can be apps without an icon on the home screen, such as the notifications. An app already in another profile says which one: ticking it moves it. Every other app uses the **default** profile (*Use by default*). In the overlay, **Profile** (among the round button's icons) does the same for the app the overlay is over: pick the profile it uses, or *New profile…*, which starts as a copy of the one in use and is named after the app. The overlay then opens again with that profile's settings, and *Its settings* opens Hiroi's settings showing that profile. With more than one profile, **Stats** names the one in use. Saved screens use the profile of the app they're from. The search page uses the profile that was in use when it opened: the overlay's, the settings pages', or the default one.
- **Which profile the settings pages show**: the one marked *Settings shown*, as with Yomitan's "Configuring profile". *Show its settings* switches to another one. With more than one profile, every settings page has the profile's name under its title. The overlay's *Marks settings* opens the marks of the overlay's profile.
- **Add profile** starts from a copy of the profile being shown. *Copy* in a profile's menu copies that one. *Rename…* and *Delete* do what they say, and the last profile can't be deleted.
- A new dictionary goes last in every profile and is on in all of them. An update keeps the old version's place and switch in each profile. If its title changes, the settings that name it follow in every profile.

The settings from before there were profiles become the first profile, "Default".

## Settings backup

*Export settings* (*Backup* in the app) writes all of Hiroi's settings into one JSON file, and *Import settings* reads one back, e.g. on another phone. It has:
- Anki: the address, deck and field, card formats with their templates, and the compact glossary, compact tags and word audio options;
- marks: rules, filters, fields, field script, display and syncing;
- audio, translation (services, language, automatic), share targets, sorting and frequencies, freezing the screen, romaji search;
- the dictionaries' order and on/off switches, by title;
- all of the above for every [profile](#profiles), with its name and apps. The default profile's settings are where Hiroi versions before profiles read them.

The dictionaries themselves go in a [collection](#dictionaries). Importing settings sets the order of the dictionaries that are installed and reports the others. A file with profiles replaces all the profiles on the phone, and its first profile becomes the default one. A file from before profiles only replaces the settings of the profile being shown.

API keys (AnkiConnect's, DeepL's, LibreTranslate's) are only in the file if you tick *Include API keys* when exporting. Without them the file is safe to share, and importing it keeps the keys the phone already has. Importing replaces the settings it has, and asks first.

## Limitations

- Chrome and WebViews only tell an accessibility service where a page's characters are if the service receives all accessibility event types. So Hiroi's service is registered for all of them; it ignores them all and only reads the screen when you trigger it.
- Text an app doesn't expose to accessibility (pictures, games, video subtitles) is only found by OCR, which misreads some of it, and nothing in apps that forbid screenshots.
- As the assistant app, Hiroi replaces Google Assistant / Gemini on the long-press gesture. Its stub speech recogniser always fails, so apps that use the *system default* speech recogniser lose voice input. Keyboards with their own voice input are not affected.

## Build

The build runs in podman, so the Android SDK never touches the host (see `Containerfile.android`). It runs the unit tests and then builds the APK. The first run downloads the SDK, the NDK and CMake for the translation's C++, and LFM2's model (230 MB); later runs reuse the cached layers and Gradle's cache. `core`'s tests also run on the host without the SDK: `./gradlew --configure-on-demand :core:test` (the app's native build wants the SDK just to be configured).

```bash
./podman-build-apk.sh            # -> build/outputs/hiroi-<version>-debug.apk, hiroi-<version>-release.apk (and hiroi-<version>-debug-androidTest.apk, the instrumented tests)
./podman-build-apk.sh --install  # also adb install -r the debug APK (needs adb on the host)
./podman-build-apk.sh --no-lfm2  # without LFM2, the better, slower translation: 230 MB smaller
```

`hiroi-release.apk` is the release build: not debuggable, and a little smaller. It's signed with the same debug key as `hiroi-debug.apk`, which the build keeps in a cache mount, so either one installs over the other and keeps the app's data. Don't publish it with that key. The APKs are named after the version they are ([Versions](#versions)), with `-no-lfm2` after it when built without LFM2; `hiroi-debug.apk`, `hiroi-release.apk` and `hiroi-debug-androidTest.apk` link to the newest build. Each version's release APK with LFM2 is kept; the other APKs only for the version built last, as a build replaces them.

The APK knows which commit it was built from: *About* at the bottom of Settings shows it, with its date, the version, Yomitan's code and Android's, and copies that for a bug report. `podman-build-apk.sh` passes it in, since the build container has no `.git`; a build with changes that aren't committed is marked so (`9ebbd92-dirty`).

### Versions

Hiroi's version comes from [CHANGELOG.md](CHANGELOG.md): its newest `## X.Y.Z` heading is the version, and Android's version code follows from it (1.2.3 is 1002003), so every new version installs over the one before. The app shows the changelog under *What's new*; after an update, a line on the home screen says so until it's opened. The changelog says when the major, minor or patch number goes up. The build fails on a `##` heading that isn't a version, or versions that aren't newest first.

The code is in two modules:
- `core`: everything that doesn't need Android, in plain Kotlin on the JVM. That's the dictionaries and lookups, Japanese, the results' HTML, Anki cards and AnkiConnect, PaddleOCR's pipeline (`PaddleOcr`, given the models to run), and the settings (through `KeyValueStore`). `LookupSession` runs the results panel: lookups, lookups from definitions, Anki and audio. It works through a `LookupHost` (the page, the main thread, texts, sound), and the page's taps reach it as JSON messages.
- `app`: the Android app on top of it. That's the accessibility service and overlay, OCR, the WebViews (`DictionaryLookup` is the results panel's host), AnkiDroid, the screens, and where settings and files are kept on the phone.

`core` has no Android imports, so its tests run on any JDK without the Android SDK.

## Emulator

`scripts/emulator.sh` runs Hiroi in an Android 15 emulator inside podman (needs `/dev/kvm`), set up like a phone in use: Japanese system language, the accessibility service on, Hiroi as the digital assistant, and a dictionary imported. The default dictionary is the app's example dictionary; you can pass your own zip instead.

```bash
scripts/emulator.sh start                 # or: scripts/emulator.sh start ~/Downloads/jitendex-yomitan.zip
scripts/emulator.sh view                  # a window showing the emulator; click and type in it yourself
scripts/emulator.sh app                   # Hiroi's example sentences
scripts/emulator.sh settings              # the Settings app, which has Japanese text
scripts/emulator.sh texts                 # text on screen and where to tap it; Hiroi's boxes sit there
scripts/emulator.sh trigger               # open the overlay, as long-pressing power does
scripts/emulator.sh tap 521 1398          # tap a box, then a word in the panel
scripts/emulator.sh screenshot            # -> build/emulator/screenshot.png
scripts/emulator.sh anki                  # AnkiDroid + AnkiConnect Android with the Lapis note type
scripts/emulator.sh ocr-test              # OCR on the saved screens in core's test resources (SavedScreenOcrTest)
scripts/emulator.sh yomitan ~/Downloads/yomitan-settings.json   # take a card format from Yomitan settings
scripts/emulator.sh fake-anki             # or: a fake AnkiConnect deck (Japanese::Core, field Word, cards in every state), much quicker
scripts/emulator.sh logcat                # Hiroi's log and crashes
```

After a code change: `./podman-build-apk.sh && scripts/emulator.sh install`. Run `scripts/emulator.sh` without arguments for all commands.

## License

Copyright (C) 2026 Kevin Thomas

GPL-3.0-or-later, see [LICENSE](LICENSE). The deinflection rules and `LanguageTransformer.kt` come from [Yomitan](https://github.com/yomidevs/yomitan) (GPL-3.0-or-later, Copyright (C) 2024-2026 Yomitan Authors), and so does the Anki note building bundled in `app/src/main/assets/yomitan/` (GPL-3.0-or-later, Copyright (C) 2023-2026 Yomitan Authors, 2020-2022 Yomichan Authors), with its libraries [yomitan-handlebars](https://github.com/yomidevs/yomitan-handlebars) and [Handlebars](https://handlebarsjs.com) (MIT) and [linkedom](https://github.com/WebReflection/linkedom) (ISC). The fallback sounds in `app/src/main/assets/audio/` come from Yomitan; `fallback-bloop.mp3` is by [UNIVERSFIELD](https://pixabay.com/sound-effects/error-8-206492/) under the [Pixabay Content License](https://pixabay.com/service/license-summary/). The launcher icon is 拾 from [Noto Sans CJK JP](https://github.com/notofonts/noto-cjk) (SIL Open Font License), turned into a vector by `scripts/make-icon.py`. The kanji parts (`core/src/main/resources/.../kanji-parts.txt`) come from [cjkvi-ids](https://github.com/cjkvi/cjkvi-ids) (Copyright (c) 2014-2017 CJKVI Database), based on the [CHISE IDS Database](https://www.chise.org/ids/) (MORIOKA Tomohiko and others, with data from Academia Sinica's CDP database), GPL-2.0-or-later. The intransitive and transitive verb pairs (`core/src/main/resources/.../verb-pairs.txt`) and the archaic yodan verbs (`yodan-verbs.txt`) are made from [Jitendex](https://jitendex.org), that is [JMdict](https://www.edrdg.org/jmdict/j_jmdict.html) (Electronic Dictionary Research and Development Group), under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), as are those files. The kanji lists (`core/src/main/resources/.../kanji-levels.txt`) have the JLPT levels of Jonathan Waller's [JLPT Resources](http://www.tanos.co.uk/jlpt/) (CC BY), via [kanji-data](https://github.com/davidluzgouveia/kanji-data) (MIT, Copyright (c) 2019 David Gouveia), and KANJIDIC's grades, strokes and frequencies ([EDRDG](https://www.edrdg.org/edrdg/licence.html), CC BY-SA 4.0); the radicals (`radicals.txt`) are EDRDG's RADKFILE (Copyright 2001/2007 Michael Raine, James Breen and the Electronic Dictionary Research and Development Group, CC BY-SA 4.0). Both files are under CC BY-SA 4.0. The kanji strokes and trees (`core/src/main/resources/.../kanji-strokes.txt`) come from [KanjiVG](https://kanjivg.tagaini.net) (Copyright (C) 2009-2011 Ulrich Apel and the KanjiVG contributors), changed (the paths rounded, the groups turned into trees), under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), as is that file. The example sentences the app downloads aren't part of it: the [Tanaka Corpus](https://www.edrdg.org/wiki/index.php/Tanaka_Corpus) as the EDRDG distributes it, from [Tatoeba](https://tatoeba.org) (CC BY 2.0 FR), and Tatoeba's furigana and list of recordings.
