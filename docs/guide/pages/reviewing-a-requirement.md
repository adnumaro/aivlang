# Reviewing a requirement

In this guide we look for problems in a requirement before anybody writes code. The Kit offers two commands for that. Neither of them uses a language model.

## Known risks

Many products make the same decisions: how people sign in, what happens to their address, who approves a publication. `aivk advise` knows some choices that go wrong. We write ours in `product.toml`:

```toml shop/product.toml
requirement = "People sign in with a provider. One review is enough to publish a draft."

[publication]
minimum = 1
distinct = true
current = false
author_vote = true
delivery = "inbox"
```

`minimum` is how many reviews a publication needs. With `distinct`, two reviews by the same person count once. With `current`, a review counts only for the text that was reviewed. `author_vote` says whether authors may review their own text, and `delivery` where the notice of a publication goes.

A file can also have the tables `identity`, for how people sign in, and `document`, for who can read each part. The [product file](https://github.com/adnumaro/aivlang/blob/v{{version}}/examples/review/product.toml) of an example in the repository has all three.

```run exit=1
aivk advise shop
```

```output
PUB02 error · publication.current
  An old review may authorize new content.
  Witness · Revision 1 is approved and revision 2 is published without review.
  Action · Bind votes to the approved revision and recheck authority at execution.
PUB03 warning · publication.author_vote
  The author can approve their own work.
  Witness · The author supplies the last vote.
  Action · Separate authorship and review or record the business exception.
S003 · Product review blocked. Resolve findings before proceeding.
```

Each finding has a code, the decision, what can go wrong, an example that shows it and what to do. An error blocks the review. A warning blocks it only with `--strict`.

The Kit reads the decisions and not the sentence in `requirement`. That one is there for people. And a review without findings covers only what the file declares.

`aivk advise --explain PUB02` explains one finding without a project.

## Comparing with the earlier version

A change can make one thing stricter and another one weaker. With `--against` the Kit compares two versions:

```toml before.toml
requirement = "One person reviews the current text of a draft."

[publication]
minimum = 1
distinct = true
current = true
author_vote = false
delivery = "inbox"
```

```toml shop/product.toml
requirement = "Two people review a draft."

[publication]
minimum = 2
distinct = true
current = false
author_vote = false
delivery = "inbox"
```

```run exit=1
aivk advise shop --against before.toml
```

```output
PUB02 error · publication.current
  An old review may authorize new content.
  Witness · Revision 1 is approved and revision 2 is published without review.
  Action · Bind votes to the approved revision and recheck authority at execution.
PUB07 warning · publication
  A previously denied publication can now pass.
  Witness · A draft with just one current approval now satisfies a two-to-one quorum change.
  Action · Review the newly accepted vote combination in decision_delta. Keep the prior rule unless the relaxation is authorized.
Approval comparison · {…,"direction":"mixed",…}
S003 · Product review blocked. Resolve findings before proceeding.
```

The new version asks for two reviews instead of one, which sounds stricter. But it also accepts reviews of an older text. The line that starts with `Approval comparison` says `mixed`: a single current review is no longer enough, and two old ones now are.

## Open questions

A request can be read in several ways, and each reader fills the gaps without noticing. `aivk reading` makes those gaps visible. We number the sentences of a request and give the types:

```toml request.toml
decision = "may `who` approve `expense` right now?"
sentences = [
  "Anyone on the team can approve an expense.",
  "Nobody approves their own.",
  "A manager approves the big ones.",
]
inputs = ["who Person", "expense Expense"]
types = """
Person(name String, manager Bool)
Expense(author String, amount Int)
"""
```

`aivk reading ticket request.toml` prints a task that we can send to several authors, who do not see each other's answers. Each one replies with a rule, and for each row with the sentence that asks for it. Here are two replies:

```json first.json
{"code": "main who Person expense Expense =\n  who.name == expense.author -> False\n  expense.amount > 500 -> who.manager\n  _ -> True", "why": [{"row": 1, "from": "2"}, {"row": 2, "from": "3"}, {"row": 3, "from": "1"}]}
```

```json second.json
{"code": "main who Person expense Expense =\n  who.name == expense.author && !who.manager -> False\n  expense.amount >= 1000 -> who.manager\n  _ -> True", "why": [{"row": 1, "from": "2"}, {"row": 2, "from": "3"}, {"row": 3, "from": "1"}]}
```

First we check one of them:

```run
aivk reading check request.toml first.json
```

```output
{…,"ok":true,
 "open":[{"literal":"500","operator":">","row":2}],
 "rows":[…]}
```

The list `open` has the number 500. The row says that it comes from the third sentence, and that sentence does not give a number.

Then we compare the two:

```run
aivk reading compare request.toml first.json second.json
```

```output
{"agree":24,…,"ok":true,"open_decisions":[
  {…,"case":{"expense":{"amount":750,"author":"b"},"who":{"manager":false,"name":"a"}},…},
  {…,"case":{"expense":{"amount":750,"author":"a"},"who":{"manager":true,"name":"a"}},…}],
 …,"situations":36}
```

There are two open decisions, each with a case that shows the difference:

- Somebody who is not a manager approves an expense of 750. How big is "big"?
- A manager approves their own expense. Does "nobody" include managers?

Those are questions for the person who made the request. Once they have an answer, the rule is easy to write.

If all the replies agree, that does not mean that they are right. They can share the same misunderstanding.
