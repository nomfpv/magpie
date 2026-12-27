# How magpie tells a bargain

The rules in short, with the numbers they use. The code is the last word, the files are named with each step.

## 1. Know the good ones beforehand (`src/book.rs`, `BOOK` in `src/eye.rs`)

- For every search an AI that may search the web writes a list: good models, the year they came out, what they bring second hand by size, and the old lines that are certainly too old
- Made anew every 7 days, or when the wishes change
- Names are matched by patterns: `#` is a digit, a `*` at the end leaves it open, a bare number counts only right after the word before it. In long texts all parts have to stand close together
- What a model brings: with four or more own ads of the same model and size their median less 10 %, but never more than the list says

## 2. Judge a new ad at once, without an AI (`State::judge` in `src/state.rs`)

- Out: something else, a part, broken, wanted, too far away, too dear, an old line, older than the year asked for
- Known good model at 78 % of its used price or less: promising
- Unknown model: a quick look has to find out what it is, but only if it costs at most 70 % of what the dearest good one brings
- A flaw in the text lowers what it is worth

## 3. Two looks (`src/eye.rs`)

| | Quick one | Thorough one |
|---|---|---|
| Sees | unknown models | only what is promising |
| At most | 800 a day, 25 old ads every 3 hours | 50 a day |
| Finds | model, year, used price, points | the last word |

- After the thorough look the used price is the middle of the list and what the look says
- A look at an ad costs about 15,000 tokens. The number of unknown ads decides what all of it costs

## 4. Ring only for the few (`State::grade`, `src/push.rs`)

All of it has to be true after the thorough look:

- 70 % of the used price or less, and 60 % of the price of a similar new one or less
- Verdict "good", no problem, 8 of 10 points or more
- The model is known and young enough, the risk of fraud is not high

No answer within 75 seconds: a model from the list, with its year, at 30 to 70 % of its used price rings anyway, marked as unchecked. Below 30 % it is mostly a board or a cracked panel. Never more than 3 per search in the list, and none older than 21 days.

## 5. Be quick (`src/engine.rs`)

- Every search looks for new ads about once a minute, day and night
- Order: promising news, new ads, promising stock, then everything that can wait
- 3.5 seconds between requests, only addresses the site's `robots.txt` allows

## Without an AI (`src/worth.rs`, `src/fit.rs`)

The price is then judged by the closest ads: words, size, storage, age and shelf decide how close, the newest count most, and the result says how sure it is.
