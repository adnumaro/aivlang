# Trust and verification

These assumptions are about knowing that a program is right when no person has read it.

## Code that no person reads can be safe

**What we assume.** A product can be safe even if nobody reviews its code, because the checks of the language and independent tests take that place.

**Why we think so.** A check does not get tired and looks at every line. It also applies in the same way to every change.

**What we have seen so far.** A warning. Five agents each added a part to the Kit, and all their tests passed. Then other agents looked for errors and found 16 that those tests had missed. That code was in Rust and Erlang, where the checks of Aiv do not reach. It shows that the tests of an author are not enough. It does not show how safe programs in Aiv are.

**What would settle it.** Independent reviewers attack programs that agents wrote in Aiv, after all the checks have passed. We count what they find, how serious it is and whether a check could have found it.

## A person who does not program can judge a contract

**What we assume.** Somebody who knows the business and not the code can read what `aivk approve` shows and notice a permission that should not be there.

**Why we think so.** The review lists addresses, calls and values, and not the program.

**What we have seen so far.** In a trial, three agents acted as approvers. Each one signed a harmless change and refused three bad ones. Two of those sent data to another place. The third wrote the secret token into the source and sent it in the body of a request. The bad changes were easy to see, and nobody argued for them. One of the agents skipped a long part of a review and signed without saying so. No person has done a review for a trial.

**What would settle it.** People who have not seen Aiv review several contracts, some with one permission too many. We count how many they catch and how many good ones they refuse.

## A small independent check can find an error of the Kit

**What we assume.** A short program that shares no code with the compiler can notice when the compiler has produced the wrong program.

**Why we think so.** Checking an answer is often simpler than producing it.

**What we have seen so far.** It works for one kind of error, wrong branches in decisions about strings. There the check found six wrong programs out of six. We have nothing like it for other kinds.

**What would settle it.** The same for each part of the compiler, with errors that somebody else plants.

## The Kit helps an author who is new to it

**What we assume.** `aivk repair`, `aivk check-rule` and `aivk reading` save work to an agent that has not used them before.

**Why we think so.** Each one answers a question that an agent would otherwise answer by trying.

**What we have seen so far.** They do what their guides say, and tests check it. We have not measured whether they save work for a new agent.

**What would settle it.** The same tasks with and without each command, counting the work until the change is accepted.
