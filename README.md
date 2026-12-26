<p align="center">
  <img src="web/icon.svg" alt="magpie icon" width="84">
</p>

<h1 align="center">magpie</h1>

<p align="center">
  <strong>Watches Kleinanzeigen for you and only calls when something shiny turns up.</strong>
</p>

<p align="center">
  Rust &nbsp;&middot;&nbsp; one small binary &nbsp;&middot;&nbsp; runs on your own server
</p>

<p align="center">
  <img src="docs/magpie.png" alt="magpie with made-up ads: searches, deals and a ready message" width="100%">
</p>

---

- **Say what you want** – a few words are enough. Price, radius, must-have and forbidden words if you like.
- **Knows what things are worth** – it learns from the ads what size, storage, age or a "Pro" are worth, then compares with the closest ones. A rare model is looked up on its own. Damage in the small print counts too.
- **Misses little** – other words for the same thing, typing errors, prices lowered later, and what came in while it was offline.
- **Smells scams** – new accounts, prepayment, prices that cannot be true. Suspicious ads are marked, not hidden.
- **Writes the message** – *Sofort*, *Fair* or *Dreist*. Copy it, or send it with one press from your own account.
- **Tells your phone** – with quiet hours, and never more than 15 times an hour.

The interface is in German, like the site.

## Run

```sh
docker build -t magpie .
docker run -d --name magpie -p 127.0.0.1:3131:3131 -v magpie:/data magpie
```

or `cargo run --release`, then open `http://127.0.0.1:3131`.

There is no login. Keep it on your own network and out of the internet.

To send messages, build the folder `hand` as a second container on the same Docker network. It holds a browser that only runs while it is needed;
you log in there yourself, magpie never sees your password. Put the same random token into a file for both.

| Variable | |
| --- | --- |
| `MAGPIE_LISTEN` | address and port, `127.0.0.1:3131` |
| `MAGPIE_DATA` | folder for searches and ads, `data` |
| `MAGPIE_HOST` | more host names the page may be opened with |
| `MAGPIE_PUSH_URL` | gets a JSON `POST` for each deal |
| `MAGPIE_PUSH_TOKEN_FILE` | file with the token, sent as `X-Magpie` |
| `MAGPIE_PUSH_CERT` | certificate of that server, if it signed its own |
| `MAGPIE_HAND_URL` | the sender, `http://magpie-hand:3132` |
| `MAGPIE_HAND_TOKEN_FILE` | file with its token, in its own folder it is `/data/hand.token` |
| `MAGPIE_HAND_PORT` | port of its login window, `3133` |

## Good to know

Kleinanzeigen does not allow automated access in its terms, so using this is your own decision. magpie reads public
pages only, needs no account for that, says who it is, leaves at least 3.5 seconds between two pages and stops for a while when the site asks
it to. It never sends a message without your press, one ad at a time and eight an hour at most. Sending from a program can still cost you the account.

## Thanks

Postcodes from [GeoNames](https://www.geonames.org) (CC BY 4.0), numbers set in [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (OFL 1.1).

MIT
