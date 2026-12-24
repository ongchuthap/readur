# Who Has to Do with Whom

Readur reads the names in your documents and works out who has to do with whom: who is married to whom, who works where, which companies sign contracts with each other, who turns up in the same papers year after year. You put documents in; the rest happens by itself, in the background, on your own server. It needs no AI provider and sends nothing anywhere. An [AI provider](ai-analysis.md) adds to it if you have one.

The same is available over the [API](api-reference.md#people-and-organisation-endpoints), over [MCP](mcp-guide.md#people-and-organisations) and with [`readur-cli diagram`](administration/cli-tools.md#readur-cli).

## What happens to a document

1. When its text has been read, Readur looks for the names of people and organisations, phone numbers, email addresses and the number of the paper, and [what the paper says of itself](ai-analysis.md#what-readur-reads-without-a-model): who issued it and who signed it. It goes by the way Vietnamese papers are written: labels such as *Họ và tên*, titles such as *Ông* and *Bà*, family names, words such as *Công ty* and *Trường*. It also looks for every name you have a record of, with or without accents.
2. For each name it decides which record it is, or that it cannot tell.
3. It reads what the paper says about them: *Họ và tên vợ*, *Đại diện: … Chức vụ: Giám đốc*, *Quan hệ với chủ hộ: Con*.
4. It counts who is in the same papers and photos as whom.

Documents you already had are read once after the upgrade, newest first, without holding up the server. When you add a person or another name for one, the archive is searched for it again.

## Names without a record

A name nobody has a record of appears on the diagrams as **tentative**: a name found in documents, no more. It is not in **People** or **Organisations**, not found by search, not counted and not exported. You make it a record when you want to, with one answer for the whole archive:

| Answer | What happens |
|--------|--------------|
| **New record** | It becomes a record like any other, with all its documents |
| **It is …**, or **Choose…** | The name joins that record; **separate** undoes it |
| **Ignore** | It goes, and is not found again |

The questions are under **Contacts**, **To decide**, and on the diagram beside the name. Not every name is asked about: one that fits a record is, and one that fits nobody you know once it is in three papers, or in a large archive in one paper of 200. The others wait on the diagram.

## Who is who

Many people share a name, so a name alone never decides anything about a person. Readur weighs what the paper prints next to the name against what the record says:

- **For**: the same date or year of birth, phone number, email or ward, and people in the same paper whom this person is known to have to do with. A rare name counts for more than a common one.
- **Against**: another year of birth, another sex, another ward.

It links by itself only when the odds are clear, about a hundred to one, well ahead of anyone else of that name, and not from the name alone. Otherwise it asks and shows the likeliest records with the reasons. A paper with another ID number than the record's is never linked, nor are two people of one name in one paper. Records are never merged without you.

An organisation known by exactly the name in the paper is linked, and so is anyone whose ID number or tax code is printed. Your answers teach the weighing how reliable each clue is in your archive.

## What the lines mean

| Line | It says |
|------|---------|
| **On record** | You entered or confirmed it, or a rule read it that has proved itself |
| **Suggested, not confirmed** | A paper says so, in the words it quotes, and nobody has confirmed it |
| **In the same documents** | No paper says what links them, but they are in the same papers or photos |

- **Suggested** relations always quote the paper. Confirm or reject them next to the diagram, or under **To decide**. A rejected one is not proposed again. Each rule is judged by your answers: when about 35 in a row were right it is believed without asking, and when it is wrong more often than right it is switched off.
- **In the same documents** needs at least two occasions. Copies of a paper count as one, and so do photos taken within six hours of each other. A paper with two names counts for more than a list with twenty, and lists of more than 30 names count for nothing. Those met only once are counted, not drawn.
- A relation with an end date is shown as past.

Pick somebody in the diagram to see what stands behind the link: every statement with its quote, and every document both are in. **Put in the middle** goes on from there.

## The diagrams

They are under **Contacts**, **Relations**. Every one can also be read as a list.

- **Everybody**: the whole archive, in groups of people and organisations that have more to do with each other than with the rest.
- **Around one**: family, work, other relations, then those often in the same papers; the closest first, 24 at a time. Narrow it to one kind, to one year or to what is confirmed.
- **Family**: generations up and down, with spouses and brothers and sisters.
- **Between two**: up to three ways of at most four steps from one to the other.
- **Around a document**: who it names, and the documents linked with it. Open it with **Show in the diagram** on the document.

In the text of a document each known name is a link to its record; **Names as links** in the reading options turns that off. Write `[[Nguyễn Văn An]]` in a note or comment and it links to the record of that name, or else to the document of that name. A record lists every note, comment and document that names it.

### Left out on purpose

- **You.** Nearly everything in your archive has to do with you, which would link everyone with everyone. Say which record is yours with **This is me** in its menu, and it is left out of the groups and of the ways between others. **Include them** puts it back for one question.
- **Those everywhere**, such as the electricity company: in at least 20 documents and more than 2 % of all. The same goes for them.
- **Secret relations**, such as a parish or an insurance policy. Neither end shows them until you ask; the diagram only says how many there are.
- Anyone you **leave out of the diagrams** in the menu of their record.

## Switching it off

Turn off **Find people and organisations in documents** under **To decide**, or use `readur-cli diagram off` or `PUT /api/parties/linking`. The names and relations it found and you did not confirm go; everything you entered or confirmed stays, and so do links made by ID number and by AI analysis. Turn it on again and every document is read afresh. The type, number, day, sender and signer of a paper are read all the same.

To keep one person or organisation out of the diagrams, use **Leave out of the diagrams** in the menu of their record.

## What it gets wrong

- It reads what recognition of the page made of it. On good scans nearly every name is found; on photos of papers taken at an angle about one in four is missed.
- It knows the forms of Vietnamese papers. In running text, letters and newspapers it finds names after a title or a common family name and misses others. An AI provider helps there.
- A given name alone, as in a list of phone numbers (*Anh Khôi*, *Cô Quế*), is not read as a name.
- Two people of the same name without a record each are one name on the diagram until you make a record for one of them.
- *Hùng* and *Hưng* count as the same letters, because recognition mixes them up; in one paper they are taken for one name.
