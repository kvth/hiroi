# Saved screens for tests

Screens saved in Hiroi (the overlay's *Save*, then *Saved screens → Export*) go here as they are, `….hiroi.zip`. `SavedScreenFixturesTest` reads each one's `tree.json` as Hiroi reads screens now and checks that the app's boxes, where the text is from and the areas left out are still what it saved. Boxes that don't say where their characters are were checked by OCR before they were saved, and are only checked to have been kept as OCR placed them, cut to the part on screen, or left out. Only screens with a `tree.json` work: those captured with the accessibility service, not with the assistant.

`SavedScreenOcrTest` in the app runs OCR on each one's screenshot, the OCR it was saved with (ML Kit before there was a choice), and checks that it reads the lines it saved, in the same places (`scripts/emulator.sh ocr-test`, on the emulator; ML Kit doesn't run on the JVM). Only screens whose OCR was done when they were saved count. `PaddleOcrModelsTest` in core reads some of their screenshots too (`../ocr/truth.json`).

A change to reading screens that changes what one of these shows fails the test. If the change is meant, save that screen again with the new build and replace the file.

They hold everything that was on screen: only add screens of text you'd publish (Hiroi's own example page, a public web page, a sample book page).
