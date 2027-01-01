# Erasing a person

Somebody asks you to forget them. In this guide we erase a person from a service whose store never deletes, look at what stays, and restore a backup without bringing anybody back.

It works in a service with [its people in the database](access-and-roles.md#people-in-the-database). A service whose people stand in a file erases nobody.

This page says what the commands do with the data of a service. **It does not say that this is enough for a law.** Ask somebody who knows the law that holds for you before real people use the service.

## What it takes

What is [about a person](access-and-roles.md#whom-a-record-is-about) is encrypted with a key of their own, in every version of every record. That key lies in one row of the database. Whoever destroys it has closed all of it at once, wherever it lies.

`aivk people erase` says what an erasure takes and what it leaves. Alone it changes nothing:

```sh
aivk people erase ana shop --postgres shop
```

For each kind of record it prints how many records go as a whole, which fields go from the others and which ones stay there. It names the records that nobody owns afterwards, says which of them nobody can change any more, and lists [what no erasure reaches](#what-stays). It reads the first [piece](storage-keys-and-audit.md#the-key) of every version for that. In one run, on a computer that did other work too, a million versions took about 20 seconds.

A person without an account has a record that stands for them. Name it by its kind and its key, as `client=KEY`. Somebody with an account and such a record is two people here, and nothing in the service knows that they are one. Erase both.

The last line has a digest of what you have read. With this digest the erasure begins:

```sh
aivk people erase ana shop --postgres shop --expect DIGEST
```

The digest stands for who it is, which kinds and fields go or stay, which kinds of record nobody owns afterwards, and for how many days you can undo it. If one of these is something else by now, the command says so and changes nothing. A number or a time in the text can be another one, because the service goes on.

## The days to think again

From then on Ana is *closed*. Nobody gets anything of hers. Her tokens and her sessions in browsers are gone. A record that is about her as a whole is not there any more, and a field that is about her says `Error(Nil)`. Her name is free, and whoever gets it has nothing of hers. From then on `aivk people erase ana` means whoever gets the name next, and its first line says that somebody else who was called so is closed, until when and with which number.

Others go on. Nobody creates a record that is about her as a whole. Whoever changes a record with a field about her does not see that field and cannot write into it. The service keeps what it had in the new version, under her key. So it still opens her key for this, to recognize a request that comes a second time, and for the commands of an operator that check or encrypt every version. It gives nothing of that to anybody.

For 7 days you can take her back:

```sh
aivk people erase ana shop --postgres shop --undo
```

Everything is as before, but she needs a new token. If somebody else has her name by then, the command asks for another one: `--undo --name ana.gil`. `aivk people list` says who is closed and until when.

Each of these commands says the moment, such as `2027-01-05 00:00 UTC`, and in JSON `2027-01-05T00:00:17Z`. It is the one of the clock of PostgreSQL. From that second on `--undo` is refused.

The undo also says how many roles on records of others are in force again. If an owner takes a role away from her while she is closed, nothing happens to it: her name is free, so the owner names somebody else, and the service does not say so. The role is there again after the undo, and an owner has to take it away once more.

Whoever would read a field about somebody who is closed gets another [number](access-and-roles.md#the-number-of-a-version) of the record, larger by a multiple of 1,000,000,000. Which multiple it is depends on who is closed, so it is another one as soon as somebody comes back or somebody else is closed, and after [new keys](storage-keys-and-audit.md#after-a-leak-of-the-key). A form or a program that has read the record without a field sends the number of that moment, and the service refuses it later. So nobody stores an empty field over what is there again. The number also tells whoever reads the record that somebody in it is closed, and later that they are back or erased.

How many days there are is for the app to say:

```sh
aivk form people/service erase_days=30
```

With 0 nobody can be taken back. Whoever is closed already keeps the moment that they have.

## The end

A timer of yours runs the next command, for example every night. It does not have the variables of your terminal. So give it `AIV_KEY_FILE`, with the path of [the root key](storage-keys-and-audit.md#the-key), and `AIV_ADMIN_DATABASE_URL`, with the address of the database and the deployment login:

```sh
export AIV_KEY_FILE=/secure/shop.key
aivk people erase --due shop --postgres shop --list /safe/shop-erased.txt
```

With [another root key](storage-keys-and-audit.md#another-key) the timer needs the new file too. Without a key that fits, the command erases nobody and says why.

It does this for everybody whose days are over, in this order:

1. It writes a line into the list, with a number and the day and without a name, and waits until the line is on the disk. It prints as `listed` how many lines the list has.
2. It destroys the key, the name and the 16 bytes that stand for the person in [references](storage-keys-and-audit.md#the-key). This is one step, and nobody opens anything of theirs after it. It waits for each request that runs, for a second at most.
3. It reads the first piece of every version. If a version has a piece of theirs, it is encrypted again without it, so that not even the size of the piece stays.
4. It takes their number out of the other tables. In the history of the roles one mark stands in its place, which everybody who was erased shares, because what happened stays.
5. It lets PostgreSQL write the table `keys` anew, because the file of the table still has the row from before.

If somebody stops the command, run it again. It goes on where the tables say, and nobody notices a difference meanwhile, because nobody opens what is left. If the list ends in the middle of a line, the next run repairs that.

One command at a time has the list. If another one has it at that moment, or if the disk cannot lock a file, as some folders of a network cannot, the command says so and erases nobody.

The service goes on meanwhile. Every request waits while PostgreSQL writes `keys` anew, and the command prints for how long that was. On the same computer it was 45 milliseconds with 20,000 people and 170 with 100,000. With a million versions the whole command took about 20 seconds, and 51 for somebody who was in 100,000 of them. No request failed in these runs, and the longest one took 0.17 seconds.

During the third step you can close the service with `aivk grants --expect N --disable` or activate other forms. Each short batch that writes versions checks the contract again.

Only the active forms say when everybody may see a record and which field is its name. If the forms of the command say something else about that, the versions of such a record stay as they are, and the command ends with `P469`. In its answer `left` counts the people who still have a piece in such a version. Nobody opens that piece.

Run the command again with the project whose forms are active. When you activate other forms, give the timer that project too.

A backup that runs at the same moment is in the way of the second step, and any transaction that began before the erasure is in the way of the last one. PostgreSQL keeps the old row for it. Then the command says what is left, and the next run goes on.

A version that does not open for anybody is named and stops nothing.

`aivk audit` says how many people are closed, how many of them are overdue and how many erasures have not ended.

## What stays

What is about nobody, or about somebody else, stays as it was. So do these:

- what others wrote about the person in a field that is about nobody or about somebody else. The forms name fields, and nobody reads what stands in them
- what an act of the program has copied into such a field. [`aivk walk`](walking-through-a-site.md#what-an-erasure-leaves) names the copies that it finds, `contracts/learns/` has a line for each, and `aivk people erase` says them again before it begins
- what somebody typed about the person into a request, if the program did not store it and the record is not about them. A version has [a digest of that request](storage-keys-and-audit.md#the-key), with which somebody with all its keys can test a guess
- what was about them in a record that has got another owner. `aivk people own` hands it over, and it is about the new owner from then on
- that their records were there: the kind, the key, how many versions there are, about how large each one is and when it was written. If an operator has chosen a key such as `client=ana`, the name stays in it
- that they were erased, as a number and a day in the table `keys` and in the list
- a page that somebody still has in a browser, and what they have copied
- what your own terminal and your logs have. `aivk people erase ana` prints the name beside the kinds of record. The command with `--due` prints only numbers

A record that belonged to them and is not about them has no owner afterwards. `aivk people own` gives one to a record that an operator has started. No command gives one to a record that people create themselves. If the forms let only the owner change such a record, nobody changes it any more. With `write.by=editor` the editors go on.

The files of the database keep old rows until PostgreSQL writes their pages again. Its log has them too, and PostgreSQL decides by itself when it uses the files of the log again. Nobody opens what was about the person in these without the old row of `keys`. An old row of a role still says with your key on which record their number had it, and no name. A copy of the files from before the erasure has the old row of `keys` too, so count it as a backup.

## Backups

A backup from before the erasure has the row with the key, and your key opens it. So the last copy of what was about somebody is gone when the last backup from before is gone. Say in `aiv.toml` how long yours live, as `backup_days = 30` under `[postgres]`, and the command prints when that is. Aiv deletes no backup.

An archive of the log of PostgreSQL counts like a backup. It has each row as it was written, also the one with the key, and it can bring the database back to a moment from before the erasure.

Somebody with such a row and your key reads the name of the person. They open what was about them in the backup. With the 16 bytes in the row they also find out which versions of today that person has written, in records of others too, because these versions stay.

## The list

The tables of a backup bring back everybody who was erased after it. Nothing in these tables says so. Only the list does, so it has to be newer than every backup that may come back:

- Give `--due` a file that does not go with the database when its disk is lost. The command writes each line there at once.
- Never copy the list together with a backup. A copy of that moment lacks whoever is erased after it.
- Keep it where nobody who has a login of the database can write. It is plain text. Whoever can write it can take a line out, or name somebody whom the next restore erases.

If the list is lost, the next run with `--list` writes a whole one from the tables, and `aivk people erased shop --postgres shop` prints it. Do that before you need it, because after a restore the tables do not have it.

## After a restore

1. Stop the timer that runs `--due`. Somebody can be closed in the tables of the backup whom you have taken back since then, and the timer would erase them. If the list has somebody who is not erased in these tables, the command erases nobody and says why. But a list without such a line does not tell it.
2. Put the tables back. Do not start the service yet.
3. Run the first command below. It changes nothing. It says how many lines the list has, who of the list is in these tables again, and who else is closed in them. With the digest from its last line, as `--expect DIGEST`, it erases the first ones again, and nobody can undo that. The tables of the backup have the forms that were active then. If the command ends with `P469` because of that, activate yours with `aivk grants` and run it again.
4. Compare the list with the tables, with the second command.
5. Whoever you had taken back after that backup is closed again. The first command and `aivk people list` name everybody who is closed. Take these people back once more.
6. Whoever you have only closed after that backup is open again, and no list has them. Close them again.
7. Start the service and the timer.

```sh
aivk people erase --from /safe/shop-erased.txt shop --postgres shop
aivk audit shop --postgres shop --deep --erased /safe/shop-erased.txt
```

If nobody was erased yet, there may be no list. Then leave out the steps 3 and 4, and look at `aivk people list` for the fifth one.

The days of somebody who is closed in an old backup can be over, and then `--undo` alone is refused, because the list could have them by now. With the list the command looks whether it does. If it does not have them, they were not erased, and the command takes them back and says since when their days were over:

```sh
aivk people erase bob shop --postgres shop --undo --list /safe/shop-erased.txt
```

Both commands of the restore print how many lines they have read, and the last run of `--due` has printed how many there have to be. They refuse a list that ends in the middle of a line or has a day that has not come yet. A list that lacks whole lines looks like any other, and only its number of lines tells it.

This audit is the one check that notices somebody who is back. It also says if the list lacks somebody who is erased.

The page about [deployment](deployment.md) says how a service gets to a server.

@checks tools/cli/tests/people_postgres.rs, tools/cli/tests/seal_lookup.rs, tools/cli/tests/project_seal.rs, just test
