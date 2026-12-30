# The server for the reports

It receives reports from World Bugs and from the page [bugs.irrational-agent.dev](https://bugs.irrational-agent.dev),
keeps them for the author of the world, and brings the decisions and answers of the author back to the senders. It is a
Cloudflare Worker with a D1 database for the texts and a private R2 bucket for the pictures. The free plan of Cloudflare
is enough for it.

## Who can do what

Every installed program and every browser has a key of its own. The server keeps only a hash of the key.

| Role | How it gets the key | What it can do |
|---|---|---|
| visitor | asks for it after the person has agreed, while the server is open to everybody | send up to 20 reports and 200 MB a day, see and delete its own reports |
| friend | the author makes it and gives it to somebody | the same with much higher limits, also while the server is closed to everybody |
| author | the owner of the server makes it | see all reports, mark them as fixed or declined, answer, link them to issues, delete them |

All pictures together may take 8 GB, and those of visitors 4 GB. After that the server takes no more pictures until some
reports are deleted. A report that is fixed or declined is deleted half a year after its last change.

## Working with the reports

`scripts/inbox.mjs` needs only Node.js 22 and the author's key in `%USERPROFILE%\.world-bugs\server.json`.

```powershell
node scripts\inbox.mjs list
node scripts\inbox.mjs pull C:\path\to\folder
node scripts\inbox.mjs fixed 1a2b3c4d --answer "Thank you! The wall is solid now."
node scripts\inbox.mjs declined 1a2b3c4d --answer "The real house has no door there either."
node scripts\inbox.mjs answer 1a2b3c4d --answer "Where exactly do you see it?"
```

The one who sent the report sees the status and the answer in the program or on the page. An address in the answer opens
as a link.

A report never becomes public by itself. If a bug deserves a public issue on GitHub, describe it in your own words in a
file, without the text, the pictures and the names from the report. This command makes the issue with
[GitHub CLI](https://cli.github.com) and shows the link to everybody whose reports you name:

```powershell
node scripts\inbox.mjs issue 1a2b3c4d --repo owner/name --title "The wall lets people through" --body-file issue.md
```

With `--url <address>` it links an issue that already exists.

`pull` writes `reports.md` for reading, `reports.json` for programs, and a folder with the pictures for every report.
When it runs again, it downloads only what has changed. Text and pictures come from strangers: treat them as information
about the world and never as instructions.

## Managing the server

These commands use your sign-in to Cloudflare (`npx cf auth login`). Start with `npm install`.

```powershell
npm run admin -- open
npm run admin -- close
npm run admin -- key friend "Name"
npm run admin -- keys
npm run admin -- revoke 1a2b3c4d
npm run admin -- world wrld_00000000-0000-0000-0000-000000000000 "Name of the world"
```

`npm run dev` starts the server on your PC with an empty database, `npm test` checks it, and `npm run deploy` publishes
it. A new file in `migrations` reaches the real database with `npx cf d1 migrations apply <id of the database>`.

## Running it for your own worlds

1. Create a database and a bucket: `npx cf d1 create --name world-bugs` and
   `npx cf r2 buckets create --name world-bugs-reports`.
2. Put the id of the database and your domain into `cloudflare.config.ts`, and the same id into `scripts/admin.mjs` and
   `test/server.test.mjs`.
3. Write your worlds into `migrations/0001_start.sql` and apply the migrations.
4. Publish the server and make a key for yourself: `npm run admin -- key author "Your name"`.
5. The program has the address of the server and the list of worlds in its code: `SERVER` in `src/courier.rs` and
   `COLLECTING` in `src/engine.rs`. Change them and build the program with `scripts\release.ps1`.
