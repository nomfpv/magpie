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
- **Knows what things are worth** – every ad is compared with similar ones: model, size, storage, variant. Damage in the small print counts too.
- **Smells scams** – new accounts, prepayment, prices that cannot be true. Suspicious ads are marked, not hidden.
- **Writes the message** – *Sofort*, *Fair* or *Dreist*. You copy it and send it yourself.
- **Tells your phone** – with quiet hours, and never more than 15 times an hour.

The interface is in German, like the site.

## Run

```sh
docker build -t magpie .
docker run -d --name magpie -p 127.0.0.1:3131:3131 -v magpie:/data magpie
```

or `cargo run --release`, then open `http://127.0.0.1:3131`.

There is no login. Keep it on your own network and out of the internet.

| Variable | |
| --- | --- |
| `MAGPIE_LISTEN` | address and port, `127.0.0.1:3131` |
| `MAGPIE_DATA` | folder for searches and ads, `data` |
| `MAGPIE_HOST` | more host names the page may be opened with |
| `MAGPIE_PUSH_URL` | gets a JSON `POST` for each deal |
| `MAGPIE_PUSH_TOKEN_FILE` | file with the token, sent as `X-Magpie` |
| `MAGPIE_PUSH_CERT` | certificate of that server, if it signed its own |

## Good to know

Kleinanzeigen does not allow automated access in its terms, so using this is your own decision. magpie reads public
pages only, needs no account, says who it is, leaves at least 3.5 seconds between two pages and stops for a while when the site asks
it to. It does not send messages on its own.

## Thanks

Postcodes from [GeoNames](https://www.geonames.org) (CC BY 4.0), numbers set in [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) (OFL 1.1).

MIT
