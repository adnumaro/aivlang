# What you trust and known limits

This page collects what Aiv does not check for you. Read it before you depend on a program.

> **No independent security audit.** Six agents of the project read the code of 0.3.0-dev.29 for faults, and 0.3.0-dev.30 and 0.3.0-dev.31 correct 53 of the 56 faults that they found. Nobody outside the project has audited Aiv. Use it only with data that you can afford to lose or to see published.

## What Aiv checks

| Aiv makes sure that | More about it |
|---|---|
| a function that other modules can call has only the effects that it names | [Effects](effects.md) |
| a module uses only what its form allows | [Modules and permissions](modules-and-permissions.md) |
| a `case` handles every alternative of a type | [Decision rows and case](decision-rows-and-case.md) |
| a record is stored only as the rule accepted it, and encrypted | [Transactions and votes](transactions-and-votes.md) |
| a person reads only the fields that they were given | [Access and roles](access-and-roles.md) |
| a program calls a real service only with an approved contract | [Contracts](contracts.md) |

None of this says that a program does what you wanted. A rule can have the right types and the wrong answer. For that you need cases that somebody else writes, as in the guide on [decisions](decisions.md#cases-that-somebody-else-writes).

## What you trust

**The compiler and the Kit.** If they have an error, the program that runs can differ from the one that you read. We test them, and tests do not find everything.

**The host of a service.** It is the part that listens for requests and talks to the database. It has the key and sees the records without encryption. Somebody who controls that process can read them.

**The person who runs it.** They protect the keys, the list of people and the logins of the database. Aiv does not check who a person is. It trusts the tokens that you give out.

**The contracts.** Aiv does what they say. It cannot know that you gave a permission to the wrong person.

**PostgreSQL and its administrators.** An administrator can delete the last versions of a record or bring back an old copy of the whole database.

**Everything it is built with.** This includes Rust, Erlang/OTP and the packages with fixed versions.

## Known limits

### The language

- A function cannot be passed to another one or stored in a variable.
- A program keeps the value of a definition without parameters and without effects until it ends, and the first use waits for it. If its computation never ends, every use waits, and one processor core stays busy until the program ends. This happens in the first run that uses the value. A function with parameters computes its result in each call, and nothing reports one that computes the same result many times. A program for Linux ARM64 with the grant `Machine` computes such a value again at each use. [What is computed and when](what-is-computed-and-when.md#what-it-costs) has the costs.
- The check for ignored results has a gap. We show it in [Results and errors](results-and-errors.md).
- A string is a string. Aiv does not know that one of them holds a password or a name, unless the type of a field in a service [says so](aiv-privacy.md).
- A long decision takes seconds to build, and `aivk run` builds the program each time. In a measurement on one computer, `aivk build` took 0.8 seconds for a decision with 4,900 rows such as `x == 1`, and 1.2 seconds when it also had to correct the source. With 4,900 rows such as `x > 1` it took 3.0 and 3.5 seconds, and for that kind the time grows faster than the number of rows.
- A build compiles as many modules at a time as the computer has processor cores, and each of them needs memory. In a measurement on a computer with 10 cores, ten modules that each have a decision of 3,000 rows such as `x > 1` needed 672 MB, so a build can run out of memory on a computer with many cores and little memory. Every build compiles all modules again, so a change in one module takes as long to build as the whole program.
- A comment of one word after a value, as in `n // half`, is refused, because `//` is a division in some languages and the Kit cannot tell which one is meant.

- If nobody reads the output of a program any more, as in `aivk run shop | head -1`, the program [ends at its next print](introduction-to-the-kit.md#answers-for-programs) and does nothing that comes after it. It cannot tell whether anybody read what it printed before.

### Pages

- [aiv/html](aiv-html.md) has the elements and attributes that its page describes and no others: no `picture`, `video` or `iframe`, no `target` for a link that opens in another tab, and no `disabled` for a field. A [drawing](icons-and-states.md#an-icon) has paths, circles and rectangles, and no text. Nothing hides a text only from a person who hears the page.
- In a service with several kinds of record a button with `html.disabled` is not in the page if its operation refuses now, because the service leaves out every such button. So it cannot show as out of use there.
- The Kit tells two [menus or dialogs](menus-and-dialogs.md) that do the same from each other by a number made of their texts. Somebody who writes a text into a record can look for one with the same number. Then the button of another row opens their text, and never another act or another link.
- Nobody has opened a [menu or a dialog](menus-and-dialogs.md) in Firefox or Safari. The Kit goes by the data of MDN there. Safari before 26.2 and Firefox before 144 open a dialog, but the page behind it can still be pressed.
- [`aivk compare`](comparing-with-a-design.md) says whether a page looks like a design in one Chromium, and it presses each control where it first appears. It does not see an animation, where the focus goes or what a key such as Escape does. A finding means that the two differ, and not which of them is right.
- A design that `aivk compare` draws runs its script in a Chromium of its own without a way out. That border is as good as Chromium and as the Kit. Somebody who does not trust a design at all can give the Kit a picture of it.
- A visitor who has not signed in cannot send [an act](forms-and-acts.md) that changes something, because every operation of a service belongs to a person.
- A service has either [several kinds of record](several-kinds.md) or lists, documents, a queue or a publication around one kind, and not both. [What this cannot do](several-kinds.md#what-this-cannot-do) has the limits of several kinds.
- Nobody can delete a record. Nobody can share one from a page either, only through its address in JSON.
- A person who loses the right to read a record can still store its key in another one if both happen within the same few milliseconds. The key shows them nothing.
- With `name.field` two records in the same one never have the same name. So whoever may create one there learns that a name is taken, also by a record that they may not see.
- A person signs in with a key that somebody gave them, and pastes it into a field. A page has no form for a password that people choose, and none to sign up.
- The service can [place a message on the page](aiv-html.md#page-message) or [in the form](aiv-html.md#form-error). A warning that the browser script shows on its own when a reply is lost still goes at the start of the form or page.
- A form cannot let a person choose which record it changes. The Kit refuses a control for that key, because the form needs the version of the record that the person saw. Give each record a form or a button of its own.
- An act can change or publish the main record of a service, and create a record inside it. It cannot change a record inside another one, because no page can read one yet, nor an item of a [list inside a record](lists-and-documents.md). In a service with documents it cannot change the main record.
- A day from a form reaches a page with a state, such as a search, and no record. A record keeps a day as text for now, as in `"2026-12-31"`.
- The words of `html.done` are cut after 2,000 bytes. They wait one minute for the next page, and a browser without cookies never shows them.
- Somebody who sends a form without having signed in, for example after their session has ended, loses what they typed. They sign in and come back to the page with an empty form.
- A form that adds a record can be sent as long as the service keeps [its keys](storage-keys-and-audit.md#the-key), also days after its page came. It still adds the record once.
- A form cannot take a file, a decimal number or a time. It cannot get another row without a new page.
- Without a script, a browser shows its own error page if the answer to a form never arrives, and not the words of the program.
- Chromium does not say of an `html.select` or an `html.date` that a person has to choose something. The words of the program say it after the form was sent.
- What the types of a page let through, such as a missing `h1` or the same `id` twice, is refused by [`aivk judge`](judging-a-page.md), which `aivk check` runs for a project with a site. `aivk build` does not run it.
- `aivk judge` computes a page with the values that the contract names, or with those of an equation. With other values the same function can give a page with a defect, such as two people with the same name whose links say the same.
- `aivk judge` does not compute a page whose view has an effect, such as one that reads the clock. It names each of them, and [an equation with sample values](judging-a-page.md#which-pages-it-judges) takes their place. A defect that only the real data has stays unseen.
- `aivk judge` stops a view after a second or 32 MB, as the service does, and says so. A page that `aivk build` writes as a file has no such limit yet.
- `aivk judge` knows what every page needs and not what this one should say. A page that shows the wrong price passes, unless [a case](cases-of-a-page.md) says which one is right. A case calls the function that builds a page, so it does not see [which page the view chooses and who gets a form](cases-of-a-page.md#what-a-case-does-not-see). Nothing says that a page has no case.
- `aivk judge` looks at one page at a time. [`aivk walk`](walking-through-a-site.md) sees that two pages have the same title, or that a link such as `html.at(Home, "prices")` leads to a place that the other page does not have.
- `aivk walk` makes its records from the types and the rule of the service. It misses a fault that needs a text with a meaning, two records that belong together, two numbers together, or a number that stands neither in the rule nor in the view. It sends no form. Whether the service would do what no page offers, it asks in memory, and not for a record inside another one. It divides a list into pages itself.
- A program can tell somebody a field that the form of access keeps from them, and the service does not stop it: a button that copies the field, a rule that decides by it, or an address of another site that holds it. [`aivk walk`](walking-through-a-site.md#who-learns-a-field-that-they-may-not-read) tells the author what it finds and writes it into [`contracts/learns/`](walking-through-a-site.md#it-stands-in-the-contracts), so whoever signs the forms or runs `aivk grants` hears of it. It finds only what its values show, so a walk that says nothing [proves nothing](walking-through-a-site.md#what-it-does-not-reach).
- `aivk serve` starts a program from its sources and does not look at who learns what in it. After a change that nobody has walked through, a service that starts this way does not wait for `aivk grants`. Run `aivk walk` before, or start what `aivk bundle` has made. The same holds if an author takes a line of `contracts/learns/` away: it comes back with the next walk, review, `aivk bundle` or `aivk deploy`, and not before.
- Before a review, `aivk bundle` and `aivk deploy` the Kit looks at a program for a minute at most. [That was enough](walking-through-a-site.md#it-stands-in-the-contracts) for eighty kinds of record with 28 fields each. A larger service, a rule that takes long or a busy computer can need more. The command then says that nobody has looked at all of it, and goes on.
- The judge treats a part that CSS hides as if it were there. In Chromium, `aivk check` can [sample text over solid backgrounds](judging-a-page.md#text-and-background-colors). A passing check does not tell you whether the colors are easy to read, every part is visible or the focus shows.
- The Kit does not know whether a text is true: a title, the `Alt` of an image or the text of a link can say something wrong. A language with a code of three letters is accepted by its form alone.
- The roles and names of a page are compared with Chromium. Nobody has compared them with Firefox, with Safari or with what a screen reader says.
- `aivk judge` does not notice every rule of the HTML standard that a page breaks. It leaves out the ones that change nothing for a person, such as a `figcaption` in the middle of a `figure`.
- A link to a page of the program leads to a page, and an address of a file to a file. Whether another site still has a page, Aiv does not know. An address from data can lead nowhere. `aivk build` finds those that lead to nothing in the site itself, but only in [the pages that it writes as files](a-site.md#a-page-that-does-not-exist).
- Aiv looks for a class in the selector of [a nonempty rule](html-pages.md#attributes). It does not check whether the declarations are valid or the selector matches the element. `aivk check` asks whether the program names that stylesheet for some page. `aivk judge` and `aivk walk` ask whether this page loads it, for the pages that they compute.
- [A site](serving-a-site.md) speaks HTTP/1.1. It does not listen on port 80 for addresses that begin with `http://`, and browsers load at most six files at a time from it. A proxy in front of it can do both.
- [A page of a service](pages-of-a-service.md) reads the main record alone. It cannot read the items of a list with documents of their own or the records of a family, and a service with several databases has no pages.
- Each question of a view to the service is a transaction of its own, so two of them can see two moments. A page may ask 32 questions.
- A session of a browser [lasts 400 days at most](pages-of-a-service.md#signing-in-with-a-browser), and no form can say that one never ends: a person cannot end their other sessions yet, and nobody would ever delete the row of such a session.
- If `session_minutes` becomes shorter and later longer again, a session that nobody used in between counts again, until the end that it had when it began. A session that somebody used after its time was over is gone for good.
- A browser can keep a whole page in its memory for a step back. After somebody has signed out, the service asks the browser to drop such pages, and the script of a private page asks again when it comes out of that memory. Nobody has tried this memory in a real browser: the Chromium of the tests does not use it, and Firefox and Safari did not run.
- Somebody who has not signed in can read [the public fields](pages-of-a-service.md#what-everybody-may-read) of a record whose address they have. A list of the public records exists only in a service with its [people in the database](several-kinds.md#what-a-view-reads). In one whose people stand in a file, a site for visitors can show a record, and cannot show which ones there are.
- Chromium [fetches a page without effects](serving-a-site.md#pages-that-come-ahead) when the pointer rests on its link, and keeps it for about five minutes. So right after a new version starts, a person can open a page of the version before. Other browsers fetch it on the click. We measured this in Chromium 160 only.
- The files of `static` are in memory while a site runs, so 200 MB of images need 200 MB.
- A view that a server runs has a limit of memory. A table with 9,000 rows of three cells was too much on one computer, and the person sees the page in `failed`.
- An address or a header of more than 8,192 bytes gets the status 414 or 431, and so does a request with more than 32 headers. If one line has more than 128 KB, the connection ends without an answer.
- A program cannot change the headers of its pages. A page can load no script, font or stylesheet of another site. It can load an image of another site only if [the contract lists that site](serving-a-site.md#images-of-another-site).
- A site that the contract lists for images learns the address of each image, the name of our site, the network address of the person and when they open the page. The program can write anything into the address of an image, also a field that only this person may read. The contract cannot say which fields may stand there.
- `aivk check` refuses an image of another site only if its address stands in the source. If the address comes from data, the image is missing on the page, and nothing tells the operator. [`aivk judge`](judging-a-page.md) and [`aivk walk`](walking-through-a-site.md) name such an image, but only in the pages that they compute.
- Aiv refuses a stylesheet in which it cannot tell what a rule names, such as `image-set(var(--photo) 1x)` or a text in a function that the Kit does not know.
- The host of Aiv sends the policy that keeps a browser from an image of another site. A page that `aivk build` writes as a file comes from another host, without that policy. There only the build itself refuses such an image.
- The address of a link can hold data too. Whoever presses the link sends that address to the other site, and Aiv does not notice.
- Some browsers look up the name of the site in a link before somebody presses it, and a program can write data into that name. The host asks them not to do that, with the header `X-DNS-Prefetch-Control`. Nobody has tried in a browser whether it obeys. A page that is a file comes without the header.
- The address of a page has a fixed number of parts, and a field takes one of them. A `/` in its value is written as `%2F`. With `Docs.path=/docs/{rest}/` the page `Docs("a/b/c")` has the address `/docs/a%2Fb%2Fc/`, and `/docs/a/b/c/` leads to no page. So a tree of documents cannot be one page with one field.
- The script that updates an open page is tested in Chromium 160 only. Nobody has run it in Firefox, in a Safari that has `precommitHandler` (27.3 and later) or with a screen reader. A browser without `precommitHandler`, such as Safari 27.2, does not use the script and loads each page in full.
- If the address of a page changes in the contract, the old address leads nowhere. Nothing keeps a list of old ones.

### Services

- Each record lives on a single PostgreSQL server. If that server fails, nothing takes its place.
- A service does not limit how many requests each person makes.
- A service reads up to 128 requests at once. Somebody who keeps more silent connections open than that can still delay everybody else.
- Each kind of service supports some shapes of data and not others. The guides say which.
- A service keeps prepared statements on its four connections to the database. If somebody changes a table or a function while the service runs, so that such a statement returns other types, one request on each connection can fail before the service connects again.
- Keep autovacuum on in PostgreSQL, as it is by default. Without it, a service can keep a plan that PostgreSQL made for a small table and become slow as the table grows.
- Nobody has tried a service behind a connection pooler such as PgBouncer. A pooler can give a service another database connection, where its prepared statements do not exist. So connect the service to PostgreSQL directly.
- There is no page to sign up. An operator adds each person, [in a file or in the database](access-and-roles.md#where-people-come-from). With the file, the list of people and roles is one file of at most 1 MiB. With 500 people, and an owner, two members and an editor for each record, that is about 7,300 records. A service in which each person creates their own records has room for about 5,200 people.
- With the file, a new person needs a new file and `aivk grants`. So does a new record, unless people create their own. Between replacing the file and activating it, the service refuses every request.
- The forms decide [where the people of a service are](access-and-roles.md#people-in-the-database). Services with a publication, collections, a queue, several databases or records under a project use the file. A namespace cannot change from one to the other. To move a service to the database, deploy a new namespace. No command moves the records of one namespace to another.
- After a leak of the key, only [`aivk migrate` with `--leaked`](storage-keys-and-audit.md#after-a-leak-of-the-key) gives the service other keys. It seals the tokens and the roles again as they are. So a role that somebody made with the leaked key stays, and no command finds it. The owner of a record sees it in the list of the people of the record and can take it away. A token that somebody added with the leaked key stays too, until the operator replaces the tokens of that person.
- `aivk audit --deep` does not open the history of the roles, because the login that it uses cannot read that table. A row of the history that does not open, also because somebody has changed its time, shows only when `aivk migrate --leaked` stops and names it.
- `aivk audit` does not open the rows of the activations for the same reason, and `aivk grants --history` does. That history says [since when somebody could read a field](access-and-roles.md#since-when-somebody-could-read-a-field) and not whether they did: a service keeps no log of what people read.
- With the people in the database: somebody who can change the tables and has an old copy of a row can put back a token or a role that was removed, give a person back a name that they had before, and remove rows. `aivk audit --deep` does not notice any of it. The page about storage has [the whole list](storage-keys-and-audit.md#somebody-who-writes-the-tables). [New keys after a leak](storage-keys-and-audit.md#after-a-leak-of-the-key) end that only for the copies made before them. They can also set back the count of the records that a person owns, and that person can then create more than the limit.
- Sharing has no limit of its own. Whoever may share a record can add any number of names. Each change adds a row to the history in the database, and each name that nobody had adds a row to `keys`. That row stays for good, also when the role is taken away and when the person is erased.
- With the people in a file, the name of a person is permanent, because their roles and the references `actor` and `author` come from it. Whoever gets a used name later is the author of what the first person wrote, and nothing stops the operator who gives it to them. With the people in the database [a name can change](access-and-roles.md#people-in-the-database) and is free again after that.
- After a leak a person keeps their number, because the history of the roles names people by it. Somebody who had the key and a copy of the database knows whose number it is. In a later copy they still see how many records and which roles that person has, and when a role changed, but not which records these are.
- A program gets a reference for who acts and for who created a record, as `actor` and `author`. It comes from [a key of the service](storage-keys-and-audit.md#the-key), so nobody finds out from a list of names whose it is. But one person has the same reference at every change of a record. Whoever reads it in a field learns which changes come from the same person. The key behind the references never changes, also not after a leak: somebody who had your key and a copy of the database can still work out the reference of each person who was in it.
- Somebody who has the password of the service login and reads the log of PostgreSQL with the parameters of the statements can repeat what a person sent. Keep the logging of parameters off.
- Where a record has [lists that several people change](lists-and-documents.md), or documents, the number of a version counts every change. So somebody who reads only a part notices that another part has changed, and how often. A client that listens to a room hears of each of these versions.
- Whoever does not read a field and may change the others can find out about how long it is. They fill up the others until the service refuses more. What they do not read counts with a rounded size, so they learn the length to about an eighth.
- How long an answer takes can tell somebody whether a record is there whose key they have, and roughly how long a hidden text in it is. On a computer that did other work too, taking a role away from a record took 1.5 milliseconds if there was no such record and 4.3 if there was a hidden one. A record with a hidden text of 7 letters took 3.1 milliseconds, and one with 300 KB took 4.3. The service chooses random keys, so somebody has to know one, unless an operator has given the record a name that others can guess.
- If the connection to the database breaks, or PostgreSQL needs more than a second to write or to answer, a change can be there although the service refused the request. Send the same request again: it changes nothing a second time.
- Each run of `aivk dispatch` [reads the whole history](delivery-and-recovery.md#how-long-a-run-takes) of the service and has ten minutes for it. There is no way yet to read only what is new.
- While `aivk migrate --leaked` runs, the service keeps running and refuses every request. Nobody has measured how long that takes now. The times here and the sizes in the next point are those of 0.3.0-dev.39, which stored the values in another format. In one run each on one computer, with PostgreSQL on it too, a million roles with their history took 54 seconds, 100,000 records 8 seconds and a million records about two minutes. Each record was small and had one version. The command converts every version, so a record with twenty versions counts twenty times, and the time grows with the number of versions. A namespace that keeps its people in a file took about as long for its records. The command waits for the database three times for each batch of up to 1,000 versions, and not once for each version. If some of them are about people, it waits twice more for their keys. With a program between the command and the database that held everything back for a millisecond in each direction, 100,000 records took 13 seconds. Nobody has tried it over a real network.
- Before `aivk migrate --leaked`, make sure that the disk of the database has room for the write-ahead log and for a second copy of the tables. The change of a million small records wrote 7,586 MB of log, and right after it the tables took 1,191 MB instead of 595. According to its documentation, PostgreSQL reuses the space of the old rows for later rows after a vacuum, and the files do not get smaller by that. Almost all of the log was whole pages, which PostgreSQL writes again after each of its checkpoints. In one run with a `max_wal_size` of 32 GB and a `checkpoint_timeout` of an hour there was no checkpoint during the change, and it wrote 1,337 MB. That is a measurement and not advice: the documentation of PostgreSQL says that larger values of both can make the recovery after a crash take longer. How much of the log stays on the disk depends on the checkpoints, the archive and the replicas of the installation.
- `aivk rebalance` reads the whole history of both servers for each project that it moves, and has five minutes for each step. If reading the history takes longer than that, the move does not finish.

### Data and keys

- The database sees more than the encrypted record: about how large it is, its version, when it is used and the columns that you ask for.
- [The root key](storage-keys-and-audit.md#the-key) comes from a file. Another program of the same account can read that file, so give the service an account of its own. There is no connection with a service that keeps keys.
- The host checks the permissions of the opened file. Whoever can replace it in [its directory](deployment.md#where-the-root-key-comes-from) can prevent a restart or choose the key of a new namespace. Erlang gives no guarantee that it wipes the key from memory after startup.
- Database passwords in connection addresses, `AIV_DISPATCH_KEY`, `AIV_DISPATCH_PREVIOUS_KEY`, `AIV_FOLLOWERS_KEY` and tokens for outside services still come in environment variables. The service removes a variable from its environment as soon as it has read it. On macOS we have seen other programs of the same account read it for as long as the service runs.
- Your key opens the row with the keys of the service, and that row opens everything else. So whoever has your key and that one row reads every record of the database, also in a later copy, until `aivk migrate --leaked` gives the service other keys.
- [Erasing a person](erasing-a-person.md) destroys the key to what is about them. It reaches no backup, no log of PostgreSQL and no copy of its files from before, and nobody has checked it against a law. The page has [the list of what stays](erasing-a-person.md#what-stays).
- The forms name fields, and nobody checks whether an answer is true. What an operation copies from one record into another is about the person of the new field, and so is what somebody writes there about anybody else. [`aivk walk`](walking-through-a-site.md#what-an-erasure-leaves) finds many of these copies and not all of them. It types a word, alone and with each text that the operation compares behind it, and finds nothing in an operation that refuses all of these. It also says nothing of a copy that has only a yes or no of the field.
- Somebody who is erased is back after a restore of an older backup. Only [the list](erasing-a-person.md#the-list) says who it was. If nobody runs the [commands of a restore](erasing-a-person.md#after-a-restore), nobody notices. If whole lines are missing in the list, as in an older copy of it, these commands pass, and only its number of lines tells it.
- Somebody whom an operator has taken back is closed again after a restore of a backup from before that. Nothing in the tables says that they had been back. If the timer of `aivk people erase --due` goes on then, it can erase them. It stops by itself only if the list has somebody who is not erased in these tables.
- The number of a record tells whoever reads it that [somebody in it is closed](erasing-a-person.md#the-days-to-think-again). It has room for about eight million cases. So of the forms that somebody has read before a closing or an undo and sends after it, about one in eight million is taken, and can store an empty field over a value.
- An owner who takes a role away from somebody who is closed hears that it is gone, and it is not. The role has no effect while that person is closed, and is there again after an undo.
- If a record is about somebody who is closed, whoever may read all of it can find out how long the hidden part is, to about an eighth: they fill up the other fields until the service refuses more.
- A version keeps [a digest of the request](storage-keys-and-audit.md#the-key) that wrote it. If somebody types something about a person whom the record is not about, and the program stores nothing of it, that digest stays after the person is erased. Whoever has all keys of the version can then test a guess about what was typed.
- A field that is about somebody can go while its record stays only if its type is `Result(T, Nil)`. That type makes [another kind](several-kinds.md#when-a-type-changes), and no command moves the records of the old one. So a field without it cannot get such an answer once there are records.
- If the [rule](several-kinds.md#a-kind-has-a-rule-and-a-form) of a kind demands a field that can go, nobody can change a record after that field went, because the service asks the rule about each change. So let the rule accept `Error(Nil)` there. [`aivk walk`](walking-through-a-site.md) names such a rule.
- A PostgreSQL as it is installed has no [hybrid key exchange](deployment.md#the-connection-to-the-database), and the connection to it stays classical until somebody changes its setting. Somebody who records such a connection could open the recording with a quantum computer. It shows the proof of the password, which rows belong to the same record or person, the roles, the times and about how large each value is. The records in it stay encrypted.
- The Kit says that a connection of its own is classical. A service does not, and neither do `aivk dispatch`, `aivk rebalance` and `aivk repartition`, because Erlang does not tell which key exchange a connection got.
- A browser that offers a hybrid key exchange, such as Chromium 160, gets it from a service with a certificate. Another client gets a classical one, and nothing says so. The same is true for the calls of a program to outside services.
- `aivk audit` [compares the database with the project](storage-keys-and-audit.md#checking) at one moment. It does not check again whether each stored change was right.
- Events that a service writes for its operator can be lost. They are not a record of who read what.

### Outside services

- The client speaks HTTP/1.1 over IPv4, with answers in JSON and a token as the credential.
- A program can call a service. There is no support for notices that the service sends on its own, such as one about a payment.
- Nothing starts the [queue of deliveries](delivery-and-recovery.md#running-it) at a fixed time, and nobody is told when a delivery needs a person. You have to run `aivk dispatch` and read its report.
- A contract cannot limit a value, such as the highest amount of a payment.
- A refusal needs a body in JSON. If a service says no with a web page or with an empty body, the program gets `Unknown`.
- The path of a call cannot hold some characters, such as a space. A text with one has to be an input, and the contract then allows any text there.
- The review of a contract shortens a long answer. It says how many values the program does not read, and does not show them. It also cuts long values and long lists that the program reads, and marks each cut. `aivk contract show` prints the whole answer.
- Restoring an old version of a project together with its signature is accepted. An approval has no end date.
- After `aivk form --merge` has joined two approvals, an operator reviews and signs the forms of the whole project again. There is no signature for a single form.
- An approval and a recording have [two signatures by two algorithms](contracts.md#signing), so it is not enough to break one of them. But both parts of a private key lie in one file, and whoever reads that file can approve.
- Where a trust file is set, the Kit needs an Erlang/OTP with OpenSSL 3.5 or newer. With an older one it answers `U020` with the version that it found, and approves nothing.
- The signature of a recording has the name of the recording in the name of its file. If you rename the recording in `samples/gateway.toml`, rename the file too.
- The Kit cannot tell an author from an approver who works under the same account of the computer.

### Other targets

[Browser clients](browser-clients.md) and [Linux ARM64](linux-arm64.md) are experiments, and each guide has its own limits.

What we think and have not checked is in [What counts as an assumption](what-counts-as-an-assumption.md) and the pages after it.
