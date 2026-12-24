# What counts as an assumption

These pages keep what we have checked apart from what we think. This page explains where we draw the line and how we write down an assumption.

## What the guides may say

A statement can go into a guide or a module page only for one of these reasons.

| The statement is about | It is there because |
|---|---|
| what the language does | a program on the page runs, and we compare what it prints with what the page shows |
| what a function, a command or a message is | the text comes from the Kit itself |
| what a service does | a test runs it, and the page names that test |
| why Aiv is made the way it is | it is a choice of ours, and the page presents it as a choice |

Everything else belongs in this group of pages, or nowhere.

## A known limit is not an assumption

Sometimes we know that Aiv does less than it promises. That is a fact, so it goes in the guide, next to the promise.

Here is an example. A function that can fail returns a `Result`, and Aiv refuses a program that ignores one:

```aiv
main!Print =
  let _ = parse("")
  print("saved")
parse text =
  text == "" -> Error("empty")
  _ -> Ok(text)
```

```output
T004 · main.main discards a Result. Return it, match Ok and Error, or pass it to a handler.
```

But the check does not see every way to ignore it. This program puts the `Result` in a tuple and reads the other element. Parsing fails, and the program still says that it saved the text:

```aiv
main!Print = print(#("saved", parse("")).0)
parse text =
  text == "" -> Error("empty")
  _ -> Ok(text)
```

```output
saved
```

A guide that showed only the first program would be wrong. It has to show both.

## How we write an assumption

Each assumption has the same four parts. Here is one of ours in full.

**What we assume.** A model trained on Aiv would write it at a much lower cost than a language designed for people.

**Why we think so.** Today an agent learns Aiv from the Kit while it works, and that lesson costs tokens in every session. A trained model would not need it. Aiv also gives the author fewer spellings to choose from.

**What we have seen so far.** No model has been trained on Aiv, so nobody has measured this. In our latest trial, roughly between a sixth and a third of the input tokens of new agents went into learning the language.

**What would settle it.** Train a model on Aiv. Give the same tasks to it and to a model that writes a language designed for people, with tests that neither of them has seen. Compare the total cost of each accepted change, and count the failed attempts and the repairs.

## When an assumption leaves this group

An assumption leaves when the last part has happened and somebody else can repeat it. If it held, it moves to the guide it belongs to. If it did not, we say so and change the language or the principle behind it. Either way, the trial stays in the [research archive](../research.html), with its method and its limits.
