<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/hero-still.webp">
  <img src="docs/readme/hero.webp" alt="magpie, a deal finder for Kleinanzeigen" width="100%">
</picture>

<h3 align="center">Say what you want. It watches the new ads, knows what they are worth, and calls when one is a bargain.</h3>

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/tour-still.webp">
  <img src="docs/readme/tour.webp" alt="the list of deals, a new search and a message ready to send, all with made-up ads" width="100%">
</picture>

<p align="center"><sub>one small Rust program on your own server · the interface is in German, like the site · the ads shown are made up</sub></p>

<img src="docs/readme/features.webp" alt="worth, scams, rules, misses little and offers" width="100%">

<details>
<summary><b>everything magpie can do</b></summary>
<br>

<details>
<summary><b>Searching</b></summary>

- A few words are enough; the usual price and some examples show up while you type
- If you like: price, the year it came out, radius, shipping, words that must or must not be there, a category, broken things too, no shops
- As many searches as you want; new ads are read about once a minute, day and night
- Looks under other names as well ("PS5" is a PlayStation 5, a "Couch" is a sofa, a "Pedelec" is an e-bike, also when it was filed as a plain bicycle), and through the whole category
- Asks for wrong spellings, too. The site finds only what is written, so nobody else sees the "Fehrnseher" or the "Playstaion 5"
- Goes through everything that already stands near you, state by state, and again twice a day: the best one may be weeks old, and a price that fell stands nowhere at the top
- Shows three per search at most, each with the reason why. Nothing good there? Then the list stays empty
- Looks again at good ones that were reserved, and tells you when they are free again
- *Aussortiert* shows what was cheap but too old, broken or something else, so you can see that nothing good got lost
- Things on the wrong shelf still count, cars with "5" and "PS" in the title do not
- Goes back over everything that came in while it was switched off, and looks again at ads whose price may drop

</details>

<details>
<summary><b>Knowing the price</b></summary>

- Learns from the ads of a search what size, storage, age, "Pro" or "new" are worth
- Then compares with the closest ones and shows them, with how sure it is
- Asks on its own what a rare model usually costs
- Reads the small print: a weak battery lowers the price, a broken screen rules the ad out
- Tells the thing from its parts: a dock is no laptop, a controller no console
- Must it be "4K", then it knows the models that have it, and compares them only with each other

</details>

<details>
<summary><b>Smelling scams</b></summary>

- New accounts, prepayment, payment links, foreign numbers, contact outside the site, prices that cannot be true
- Says what speaks for an ad and what against it
- Marks suspicious ads and leaves them in the list, so a real bargain is never lost to a guess

</details>

<details>
<summary><b>A second look by an AI, if you like</b></summary>

- Looks up beforehand which models are good, when they came out and what they bring second hand, by size. So a new ad is judged in an instant: an old set is cheap because it is old, and that is no deal
- Calls only for a good, recent model at least 30 % below what exactly that one brings, and well below a new one
- Two at work: a quick one (Mistral 5 Flash) finds out what the unnamed ones are, "LG TV, 250 €", from the photos. A thorough one (you pick it) sees only what is promising and has the last word
- Reads the text and sees the photos: a projector screen is no TV, and that line on the panel is a crack
- Says in a sentence what the thing is and whether it is worth it, and what to ask the seller
- No answer after 75 seconds? A known model far below its price rings anyway, marked as unchecked
- Goes through what already stood there every three hours
- Knows what matters to you, if you write it down: "no burn-in", "low step, for someone of 1.80 m"
- Only what is certain takes an ad off the list, and then it is found under *Aussortiert*
- Haiku and Sonnet may search the web for a model they do not know: what it is, its weak spots, what it costs used
- You pick who has the last word: Mistral 5 Flash, Haiku 5.5, Sonnet 5.6, or nobody, then only the prices count (see [below](#a-second-look))

</details>

<details>
<summary><b>Writing the message</b></summary>

- Three offers for each ad: *Sofort* takes it at once, *Fair* asks for a bit less, *Dreist* for a lot less
- Copy the text and open the ad, or send it from your own account with one press (see [below](#sending-with-one-press))
- Five seconds to change your mind, and it remembers whom you wrote to

</details>

<details>
<summary><b>Telling you</b></summary>

- Sends each deal as JSON to an address of yours, which passes it on to your phone (see [below](#deals-on-your-phone))
- Quiet hours, and never more than 10 an hour
- The page works on a phone, too, and can be put on the home screen

</details>

</details>

## Hands on the keyboard

<img src="docs/readme/keys.webp" alt="the shortcuts, also listed as text below" width="100%">

<details>
<summary><b>the shortcuts as text</b></summary>
<br>

| | |
|---|---|
| New search | <kbd>N</kbd> |
| Filter the list | <kbd>/</kbd> |
| Next / previous deal | <kbd>J</kbd> / <kbd>K</kbd>, or the arrow keys |
| Open the ad | <kbd>Enter</kbd> |
| Copy the message | <kbd>C</kbd> |
| Save / hide | <kbd>S</kbd> / <kbd>X</kbd> |
| Close | <kbd>Esc</kbd> |

</details>

## Careful by design

| | |
|---|---|
| **the site** | reads public pages only, at least 3.5 seconds apart, says who it is, and waits when the site asks it to; its questions keep to the site's `robots.txt` |
| **your account** | not needed for searching. for sending you log in yourself, magpie never sees the password |
| **your messages** | none goes out without your press. one ad at a time, eight an hour at most |
| **your data** | stays in one folder on your machine. only if you set up a second look, Mistral or Anthropic gets the ads and what you wrote down as important, without your name or the seller's |

Kleinanzeigen does not allow automated access in its terms, so using magpie is your own decision. Sending from a program can cost
you the account.

## Get it

With Docker:

```
git clone https://github.com/nomfpv/magpie
cd magpie
docker build -t magpie .
docker run -d --name magpie --restart unless-stopped -p 127.0.0.1:3131:3131 -v magpie:/data magpie
```

Or with a recent stable [Rust](https://rustup.rs) toolchain, on Linux or Windows:

```
cargo run --release
```

Then open `http://127.0.0.1:3131`, enter your postcode in the settings and add a search. It needs a few minutes to learn the prices.

There is no login. Keep it on your own network and off the internet.

<details>
<summary><b>all settings</b></summary>
<br>

| | |
|---|---|
| `MAGPIE_LISTEN` | address and port, `127.0.0.1:3131` (in the container `0.0.0.0:3131`) |
| `MAGPIE_DATA` | folder for searches and ads, `./data` (in the container `/data`) |
| `MAGPIE_HOST` | names the page may be opened under besides IP addresses, comma separated |
| `MAGPIE_PUSH_URL` | where deals are sent to |
| `MAGPIE_PUSH_TOKEN_FILE` | file with the token for it |
| `MAGPIE_PUSH_CERT` | file with its certificate, if it signed that itself |
| `MAGPIE_VIBE`, `MAGPIE_CLAUDE` | the programs `vibe` and `claude`, for the second look |
| `MAGPIE_VIBE_KEY_FILE`, `MAGPIE_CLAUDE_KEY_FILE` | files with their keys |
| `MAGPIE_AI_PER_DAY` | quick looks per day at most, `800`; a sixteenth of that for the thorough one |
| `MAGPIE_HAND_URL` | the sender next door |
| `MAGPIE_HAND_TOKEN_FILE` | file with the token for it |
| `MAGPIE_HAND_PORT` | port of its login window, `3133` |

</details>

### On your desktop

The folder [`desk`](desk) is a native Windows app for the same server: the list, the messages, the searches, a small popup for every
new deal, and a tray icon that keeps watching while the window is closed. With Rust installed:

```
powershell -ExecutionPolicy Bypass -File desk\install.ps1
```

It asks `http://127.0.0.1:3131`. If magpie runs on another machine, enter its address in the settings.

### Deals on your phone

magpie sends a `POST` to `MAGPIE_PUSH_URL` with the token in the header `X-Magpie`, and expects `{"ok": true}` back:

```json
{"verb": "do", "name": "deal", "args": {"key": "deal:123", "title": "…", "body": "…", "url": "https://…", "copy": "the message", "hot": true}}
```

What brings it to your phone from there is up to you.

### A second look

Prices alone do not tell what a thing is. Let a model read the text and see the photos of each deal before you are told:

```
docker build --target eye -t magpie .
```

Then put a key into the data folder, best both, and pick who has the last word in *Einstellungen*. The list of good models needs
Claude, because it has to be looked up on the web:

| | |
|---|---|
| `vibe.key` | a key for [Mistral Vibe](https://docs.mistral.ai/vibe/code/cli/work-with-cli) |
| `claude.key` | what `claude setup-token` prints, or a key for the API |

They may only look at the photos, and Claude may search the web, but not open addresses: no shell, no writing, nothing outside their
folder. A look takes about ten seconds. Without an answer the deal comes without it.

### Sending with one press

The folder [`hand`](hand) is a second container with a browser in it, which only runs while it is needed. Both share a token:

<details>
<summary><b>set it up</b></summary>
<br>

```
mkdir -p data hand-data
openssl rand -hex 32 | tee data/hand.token > hand-data/hand.token
docker network create magpie
docker build -t magpie-hand hand

docker run -d --name magpie-hand --network magpie --shm-size 512m -p 127.0.0.1:3133:3133 -v ./hand-data:/data magpie-hand
docker run -d --name magpie --network magpie -p 127.0.0.1:3131:3131 -v ./data:/data \
  -e MAGPIE_HAND_URL=http://magpie-hand:3132 -e MAGPIE_HAND_TOKEN_FILE=/data/hand.token magpie
```

Then *Einstellungen → Direkt senden* opens the login window. To use it from another device, put a certificate with its key into
`hand-data/window.pem`, so that nobody on the network can read along.

`hand-data` holds your login. Treat it like a password.

</details>

## Contributing

Bug reports and ideas are welcome in the [issues](https://github.com/nomfpv/magpie/issues). For a wrong price or a missed ad, the title
and what you expected help most.

<sub>MIT, see [LICENSE](LICENSE). Not connected to Kleinanzeigen. Postcodes from [GeoNames](https://www.geonames.org) (CC BY 4.0), numbers set in [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (OFL 1.1).</sub>
