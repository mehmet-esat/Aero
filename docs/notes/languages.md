# Languages

Aero speaks English, Turkish, German, French, Spanish and Russian. It starts in the language of Windows, or in English if Windows has another one. The choice is on the first page of the setup and under General in the settings.

What the choice changes:

| Part | When |
| --- | --- |
| Aero's own texts, the date, units, names of keys, the menu of a page, the reading view | At once |
| The language pages are translated into, unless another one was chosen there | At once |
| Chromium's own dialogs, and the language sites are asked for (`Accept-Language`) | After a restart |
| Names and descriptions of extensions, where the extension has the language | When its list is read again, at the latest after a restart |

The installer takes the language of Windows, too. The setting stays on its computer and is not synced.

## How it works

The code holds the English text: `tr("New tab")`, or `tr_with("Version {0}", &[&version])` where something is put in. Each language has a file in `crates/aero-core/src/lang` with pairs of the English text and its own. A text that is missing there shows in English.

- `tr` and `tr_with` take a literal, without escapes, so that a test can find it.
- Sentences are never put together from pieces: other languages have another order. Numbers stand so that no plural is needed ("Downloads still running: {0}").
- A name that is stored in the database is not translated. `Backdrop::name` is what is stored, `Backdrop::label` is what is read.
- Use typographic apostrophes and quotation marks in the texts.

`cargo test -p aero-core lang` lists texts that a language lacks, texts that are used nowhere any more, and texts whose `{0}` do not match.

## Correcting a text

Change it in the file of the language, for example `crates/aero-core/src/lang/fr.rs`. Nothing else is needed. The German, French, Spanish and Russian texts have not been read by a native speaker yet, so corrections are welcome.

## Adding a language

1. Copy `de.rs` to a file named after the code of the language and translate the second text of each pair. The fields at the top are explained in `mod.rs`; `chromium` is the name of a file in `target\release\locales`, such as `pt-BR`.
2. In `mod.rs`, add the module and put the language into `ALL`.
3. In `installer/aero.nsi`, add a `MUI_LANGUAGE` line and one `LangString` for each of the texts there.
4. Run the test above, then build and look at the setup, the settings, the menus and the memory panel: long words are where things go wrong.

`scripts/package.ps1` takes the files of Chromium for the languages it finds, so nothing has to be added there. The font is Segoe UI. Latin, Cyrillic and Greek scripts work; right-to-left scripts have not been tried, and the interface does not turn its layout around for them.
