# kiokurs

A small, terminal-based spaced-repetition ("flashcards") tool built on the
SuperMemo-2 (SM-2) algorithm. Cards live in a single SQLite database, are added
from the command line or a creation wizard, and are reviewed in an interactive
TUI.

## Features

- **Four card kinds**
  - **Fill-gap** — a word with selected graphemes hidden behind `..`.
  - **Letter-gap** — one or two adjacent letters hidden as a single blank; the
    prompt shows both choices (e.g. `а(л/лл)егория`), and the answer is the
    whole word, like fill-gap.
  - **Joined / separate / hyphen** — a `?` hides where a space, hyphen, or no
    separator belongs; the answer is the complete form (e.g.
    `сколько?нибудь` → `сколько-нибудь`).
  - **Translation** — a foreign-word pair with ISO-639 language codes.
- **Creation TUI** — `kiokurs create` (or plain `kiokurs add`) walks through
  every card kind with live previews and grapheme-aware editing.
- **SM-2 scheduling** — easiness factor, interval and repetitions tracked per card.
- **SQLite persistence** — one file, XDG-aware default location.
- **Group menu TUI** — pick a deck, see its due-today and total counts, then
  answer cards and grade your recall 0–5.
- **Grapheme-aware editing** — the cursor and answer editing respect Unicode
  clusters (accents, emoji, combining marks count as one unit).

## Requirements

- Rust **1.85+** (the crate uses the 2024 edition).
- A system `libsqlite3` (the `rusqlite` crate is not built with the bundled
  feature).

## Build

```sh
cargo build --release
# binary at ./target/release/kiokurs
```

## Quick start

```sh
# Add a fill-gap card: word "grapheme", hide graphemes at 0, 3 and 5
kiokurs add fill-gap grapheme -g 0,3,5 -G demo

# Add a letter-gap card: "аллегория", blank letters 1-2, prompt "а(л/лл)егория"
kiokurs add letter-gap аллегория -s 1 -l 2 -G demo

# Add a joined/separate/hyphen card: prompt "сколько?нибудь", answer "сколько-нибудь"
kiokurs add separator "сколько-нибудь" -s 7 -G demo

# Add a translation card (English -> Spanish); you will type the target, "hola"
kiokurs add translation EN hello ES hola -G demo

# Create cards interactively (choose the kind, see a live preview)
kiokurs create

# See what you have
kiokurs list

# Open the group menu and review due cards
kiokurs tui

# Remove a nota by its id (shown by `list`)
kiokurs remove 42
```

## Commands

The global `--db <PATH>` option (any subcommand) points at the database file.
Default path: `$XDG_DATA_HOME/kiokurs/kiokurs.db`, falling back to
`$HOME/.local/share/kiokurs/kiokurs.db`.

```
kiokurs [--db PATH] tui
kiokurs [--db PATH] create
kiokurs [--db PATH] add            # same as `create`
kiokurs [--db PATH] add fill-gap <WORD> -g <0,3,5> -G <GROUP>
kiokurs [--db PATH] add letter-gap <WORD> -s <START> -l <1|2> -G <GROUP>
kiokurs [--db PATH] add separator <ANSWER> -s <SPLIT> -G <GROUP>
kiokurs [--db PATH] add translation <SOURCE_LANG> <SOURCE_WORD> <TARGET_LANG> <TARGET_WORD> -G <GROUP>
kiokurs [--db PATH] list [--group <GROUP>]
kiokurs [--db PATH] due
kiokurs [--db PATH] remove <ID>
```

Notes:

- `-g`/`--gaps` (fill-gap only) takes 0-based **grapheme** positions, comma
  separated. Positions outside the word are rejected at add time. Omitting `-g`
  creates a card with no hidden graphemes.
- `-s`/`--start` and `-l`/`--len` (letter-gap only) select the contiguous blank:
  its 0-based grapheme start and its length (1 or 2). The prompt shows the blank
  as the spelling choices, e.g. `а(л/лл)егория`, so the length is not revealed.
  Type the whole word (`аллегория` in this example); as with fill-gap, the
  stored spelling must match exactly.
- `-s`/`--split` (separator only) is the 0-based **grapheme** index of the
  hidden separator or join boundary. A space or hyphen there becomes `?`;
  otherwise `?` sits between two graphemes. Type the complete correct form.
  Examples: `сколько-нибудь` split `7` → `сколько?нибудь`, `в виде` split `1`
  → `в?виде`, `вконец` split `1` → `в?конец`.
- `-G`/`--group` selects the deck; default `default`. (Lowercase `-g` is gaps,
  uppercase `-G` is group.)
- Language codes are common ISO-639 codes, matched case-insensitively
  (`en`, `EN`, `Es`, …).
- For translation cards the source word is shown as the prompt and the **target
  word is the answer you type**.
- `remove <ID>` deletes a single nota permanently. The id is the first column of
  `kiokurs list` / `kiokurs due`.

## TUI controls

**Group menu** (opens on `kiokurs tui`)

The menu lists `All groups` and every deck, with the number of cards due today
and the total number of cards in each. `All groups` shows the sums. If a group
has nothing due, the menu stays open with a notice.

| Key        | Action                                           |
| ---------- | ------------------------------------------------ |
| `↑` / `↓`  | Move between `All groups` and each deck          |
| `Enter`    | Review the due cards in the selected group       |
| `Esc`      | Quit                                             |

**Answer screen**

| Key                   | Action                          |
| --------------------- | ------------------------------- |
| _(typing)_            | Edit the answer                 |
| `←` / `→`             | Move the cursor                 |
| `Backspace` / `Delete`| Delete before / under the cursor|
| `Enter`               | Submit and score the answer     |
| `Esc`                 | Back to the group menu          |

For **letter-gap** cards the prompt looks like `а(л/лл)егория`; type the whole
word (`аллегория`), as with fill-gap. The alternatives are shown so the card
tests whether you know the correct spelling. For **joined / separate / hyphen**
cards, `?` marks the choice point, e.g. `в?виде`; type the full correct form
(`в виде`).

**Quality screen** (grade your recall, SM-2 quality 0–5)

| Key        | Action                                   |
| ---------- | ---------------------------------------- |
| `0`–`5`    | Grade directly (0 = blackout, 5 = perfect)|
| `↑` / `↓`  | Move the selection                       |
| `Enter`    | Confirm the selected grade               |
| `Esc`      | Go back to the answer                    |

Grading persists the updated schedule and advances to the next due card. When
the selected queue is empty the TUI shows `All done!` — press `Esc` to return
to the group menu, where the counts have been refreshed.

After you submit, the quality screen reviews your attempt: it shows **your
answer** and the **correct answer** on separate lines, with mistakes highlighted
in red (extra characters you typed and characters you missed), plus a green
`Correct` / red `Incorrect` header.

**Creation screen** (`kiokurs create`, or `kiokurs add` with no arguments)

| Key                   | Action                                          |
| --------------------- | ----------------------------------------------- |
| `↑` / `↓`             | Choose a kind, move fields, or cycle groups    |
| `Tab` / `Shift+Tab`   | Move to the next / previous field               |
| _(typing)_            | Edit the selected text field                    |
| `←` / `→`             | Move the cursor, or adjust start/length/split   |
| `Space`               | Toggle the selected letter (fill-gap)           |
| `Enter`               | Next field; on the last field, save             |
| `Ctrl+S`              | Save from any field                             |
| `Esc`                 | Back to the kind picker (save screen: exit)     |

The wizard shows a live preview while you type:

- **One/two-letter blank** — type a word, move the blank with `←`/`→`, and set
  its length. The preview uses the choice notation, e.g. `а(л/лл)егория`, and
  the answer line shows the whole word you will need to type.
- **Joined / separate / hyphen** — type the full word or phrase, then move the
  split marker with `←`/`→` until the `?` sits where the separator belongs. The
  preview shows the prompt and the complete answer.
- **Fill-gap** — type a word, then move over its graphemes and press `Space` to
  hide or reveal each one.
- **Translation** — fill in the source language, source word, target language,
  target word and group, with a prompt/answer preview.

The form lists every deck already present in the database under the fields.
When the **Group** field is selected, `↑`/`↓` cycles through those known groups;
you can still type a new one. After saving, press `Enter` to create another card
or `Esc` to exit. Database migration is automatic: existing decks gain the new
`gap_start`/`gap_len`/`split_at` columns the first time the updated binary opens
them.

## How scheduling works

Grading maps to an SM-2 quality `q` (0–5). After each answer (`sm2::update`):

- The easiness factor (EF) is updated from `q` and clamped to a minimum of
  `1.3` (a perfect answer nudges EF up by `0.1`).
- **Failed recall** (`q < 3`): the repetition count resets and the interval
  becomes 1 day.
- **Successful recall** (`q >= 3`): intervals follow the classic sequence
  `1 day → 6 days → interval * EF`.
- The next due date is computed from **the day of review** (`today + interval`),
  so overdue cards are rescheduled forward rather than drifting.

## Database

A single `notas` table:

| Column        | Meaning                                          |
| ------------- | ------------------------------------------------ |
| `id`          | Primary key                                      |
| `kind`        | `fill_gap`, `letter_gap`, `separator` or `translation` |
| `word`, `gaps`| Fill-gap payload (`gaps` as `"0,3,5"`)           |
| `word`, `gap_start`, `gap_len` | Letter-gap payload (span start and 1–2 length) |
| `word`, `split_at` | Separator payload (full form and `?` grapheme index) |
| `source_lang`, `target_lang`, `source_word`, `target_word` | Translation payload |
| `group_name`  | Deck                                             |
| `interval`, `repetitions`, `easiness` | SM-2 state             |
| `due_date`    | Julian day                                       |

`list` includes every card; `due` and the group menu only include cards whose
`due_date` is today or earlier, ordered oldest first.

## Project layout

All modules live in `src/main.rs`, layered bottom-up:

- `lang` — ISO-639 language codes.
- `cards` — `FillGap`, `LetterGap`, `Separator`, `Translation`, the `Card`
  trait, and SQLite column mapping.
- `sm2` — pure SM-2 math (`Quality`, `Scheduling`).
- `nota` — a card plus its schedule and deck.
- `database` — SQLite persistence.
- `cli_api` — the command-line surface.
- `tui_api` — the interactive terminal interface.

## Development

```sh
cargo fmt
cargo build
cargo clippy --all-targets
```
