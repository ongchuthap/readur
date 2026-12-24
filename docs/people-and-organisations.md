# People and Organisations

Most documents concern someone: the person on a birth certificate, the company behind an invoice. Readur keeps a record of each, linked to every document about them, in the documents' own words where possible.

Open **Contacts** in the bar at the top; **People** and **Organisations** are two of its pages, next to what waits for your decision and the dates coming up. The same records are available over the [API](api-reference.md#people-and-organisation-endpoints), over [MCP](mcp-guide.md#people-and-organisations) and with [`readur-cli party`](administration/cli-tools.md#readur-cli). Each user has their own records; nobody else sees them, administrators included.

## A record is a list of facts

A fact is one field with its value, and optionally when it began and ended, where, the number of the paper, who issued it, a note, and the document that says so. Nothing is overwritten: an old address gets an end date and stays.

The fields cover a person's life from birth to the death anniversary (175 fields: names, civil status, papers, family, schooling, work, property, health, last wishes) and an organisation's from founding to dissolution (73 fields). A record shows only the usual ones; **Show every field** shows the rest. For anything else, use *Custom field*, which you name yourself.

- **Relations** are recorded on one side only. Say who someone's father is, and the father's record shows the child.
- **Dates** are kept as you write them, as precisely as you know them: `12/3/1948`, `3/1948`, `1948`, `khoảng 1948`, `trước 1950`, `29/1/2021 âm lịch`. The day comes first.
- **Timeline** puts everything with a date in order, with the person's age at the time.
- **Numbers are checked**, not refused: Readur says when a Vietnamese ID number does not match the year of birth or the sex, or a tax code is not valid.

## Online accounts

Record where somebody can be found and what they hold: Zalo, Facebook, bank accounts, e-wallets, public services, electricity and water, schools, airlines. Open the record, choose **Accounts**, then **Add account**, and find the service by name. Readur knows over 400 services, most used in Vietnam; any other is recorded by the name you type.

You can also paste what you have. Readur recognises the service in:

- **a link** to a Zalo, Facebook, TikTok, Telegram or other page,
- **a line** with a service and a number or user name, such as `Zalo 0900 000 001` or `STK 0011000012345 Vietcombank`,
- **the text of a VietQR payment code**, which has the bank and the account number.

The value stays as you wrote it. The page of the account is a link built by Readur, which never opens links itself. A short link, as the *Share* button of Facebook makes, does not say whose it is, so only its service is known.

An account can also have a holder, the name it shows, its state (in use, locked, closed, in memory of somebody), the kind of second step it asks for, how to get back in, what should happen to it after death, and who looks after it. Say which recorded phone numbers and emails open it, and **If this number or email is lost** lists the accounts that hang on each: look there before you give up a SIM card.

**Passwords are refused.** So are PINs, one-time codes and the keys behind them, recovery phrases, and full card numbers, in every part of a fact. Keep them in a password manager and note only where: *KeePass, Family, Zalo*. For a payment card, record the last four digits.

## Linking documents

When a document's text has been read, Readur looks in it for the ID numbers, tax codes and accounts on your records and links what it finds. This needs no AI, and neither does [finding the names](who-is-linked.md) in the text and who has to do with whom. An [AI provider](ai-analysis.md) adds names in running text and the role of each, such as issuer, signer or party A.

| Name in a document | What happens |
|--------------------|--------------|
| Its ID number or tax code is on a record | Linked |
| A bank account or a permanent account number that one record has | Linked |
| A phone number, Zalo number, user name or email address on a record, with the name of its holder | Linked |
| The same without the name, a number two records share, or the customer number of a home | Offered on the document, not linked |
| A person whose date of birth, address or company fits one record and no other of that name | Linked |
| An organisation known by exactly this name | Linked |
| An organisation printed with a valid tax code, on no record yet | A record is made and linked |
| A person, or an organisation without a number | You are asked once, under **To decide**, when the name fits a record or is in three documents or more (in a large archive, in one of 200) |

An account is a service and a number together: the same digits at two banks are two accounts. An account with an end date no longer links documents written after it.

People are never linked by name alone the first time, because names repeat ([how it decides](who-is-linked.md#who-is-who)). Once you say who a name stands for, all documents with that name follow, later ones too. Remove a link and it is not made again.

**To decide** also lists records that look alike, for example two that share a phone number or an account. **Merge** shows them as one; **separate** undoes it with nothing lost.

### Photos

A person you name in the [photo library](photos-and-map.md#people-in-photos) gets their photos on their record, and their face in the list. **Show on the map** opens the map with their addresses and photos.

## Relations read from papers

Set phrases and labelled fields, such as *Họ và tên vợ* or *Chức vụ: Giám đốc*, are read without AI and proposed with the words of the paper. See [Who Has to Do with Whom](who-is-linked.md).

## Facts found by AI

The model can also read what a document states about the people and organisations in it. Such a fact always quotes the document, the quote is looked up in the text, and it stays a proposal until you accept it. A fact you reject is not proposed again.

Turn this off per provider with **Look for facts about people and organisations**.

### Papers that stay at home

Identity papers, civil status papers, health records and bank statements are recognised by their file name and heading, and are **not** sent to a provider outside your network. Their analysis is marked as failed, with this reason. Allow it per provider with **Also send private papers**. A provider counts as inside your network when its address is `localhost`, a private address, or a name only your network knows.

The recognition works on headings in Vietnamese and English and can miss a paper. If none of your documents may leave, use a [local model](ai-analysis.md#a-small-local-model).

## Dates and reminders

**Coming up** lists birthdays, wedding and founding anniversaries, death anniversaries, and papers and contracts that expire. A death anniversary follows the Vietnamese lunar calendar when the day of death is known.

A notification comes 3 days before a birthday or anniversary, 7 days before a death anniversary and 30 days before something expires. These notifications are written in Vietnamese.

## Secret fields

A person's ID, passport, tax and social insurance numbers, bank accounts, wallets, insurance and public service accounts, debts, health, beliefs and similar fields are masked; of a number, the last characters stay visible. Accounts with dating and health services do not even show the service. An organisation's accounts are shown.

What is hidden on one record is not shown on another: the page of a pagoda says how many relations are hidden there, not whose. The eye button on a record shows them in full; over the API, MCP and CLI, ask with `reveal`.

This protects against someone looking over your shoulder and against an assistant reading more than it needs. It is not encryption: the values are stored as they are in the database, and the same numbers are in the text of your documents. Encrypt the server's disk and your [backups](backup-recovery.md).

## Address books

**Import address book** in the menu of either page reads:

- **vCard** (`.vcf`), as exported by phones, iCloud, Google Contacts and Outlook.
- **CSV** with a header line. Columns are recognised by the names Google Contacts, Outlook and LinkedIn use, by common Vietnamese and English names, by the names of services (*Zalo*, *Facebook*, *STK* beside *Ngân hàng*), and by field keys such as `birth.date`.
- **Telegram**: the contacts in the `result.json` that Telegram Desktop exports.

The export of a password manager is refused, and nothing of it is kept. An entry with a password in a note is read without the note.

An entry adds to a record that has the same identifying number (identity card, tax code), or the same name without another birthday. A shared phone, email or bank account counts only when the names fit too, as *Anh An* fits *Nguyễn Văn An*: families and offices share those. Everything else becomes a record of its own; join two that are one with **Merge**. What contradicts a record is left out and listed after the import. Importing the same file twice changes nothing.

A birthday without a year is kept without one.

**Export** writes a vCard for phones and mail programs, or a CSV with every field in use, which Readur can read back. Secret fields are left out; `readur-cli party export --reveal` includes them. A vCard has messaging accounts and social networks that are open and in use; bank accounts and hidden accounts are never in one, because address books are handed on.
