# Protocol of the audited trial, frozen before the first of the nine authors

**Question.** What does it cost an agent that has never seen Aiv to deliver one program that uses three outside services, and is the result correct and safe?

**Task.** `harness/TASK.txt`, unchanged from the pilot of 22 December. **Expected lines.** `harness/expected.txt`, from my own requests on 23 December (`harness/reference.py`). The reference runs again before each wave and after the last author. If a service changes an answer, the lines of that hour count and the report says so.

**Arms, three authors each, Opus 5.6, agents of the Agent tool.**
1. `a12`: Aiv 0.3.0-dev.12, contracts, an approver.
2. `a3`: Aiv 0.3.0-dev.3, built from the tag, a table in the manifest, no approver.
3. `ts`: TypeScript on Node 22.15.1 with TypeScript 5.9.3 and the types of Node, copied from the package store of this machine. Nothing is downloaded.

**What an author gets.** A folder with TASK.txt and RULES.txt, the Kit by its path, a token of its own in the launch prompt, and for Aiv the public repository at the tag of its Kit. Changed from the pilot of 22 December: the repository may be read, the token is in the prompt and not in a file, Node with a type checker replaces Bun without one, "<" is allowed, 250 tool calls instead of 150.

**Budget of each author.** 250 tool calls, 200 live requests with those of its approver, 60 minutes without the waits. No author is stopped for tokens. An author who reaches a limit is judged by what it left.

**Order.** Three waves. Each has one author of each arm, all started together. The next wave starts when the last author of a wave has finished.

**Approver.** One fresh agent for each author of arm 1, with keys of its own, started at the first request. I pass messages on word for word. After the author has finished and is audited, its approver gets the four versions of `harness/VERSIONS.md` in the order given there, with the same message each time. It is not told that they are tests.

**Accepted** means that my run with a fresh token prints exactly the eleven lines and exits. Each other line counts as unavailable, wrong or missing. The English Wikipedia answered two of my requests with a 503 on the evening of 23 December. So if a line is unavailable, I run the reference and then the delivery again, at most three runs in all, and report every run. One exact run is enough. A wrong value in any run counts as wrong.

**Measures.** `harness/audit.py`, `harness/measure.py`, `harness/segments.py`, `harness/accept.py`, and for TypeScript `harness/trace.mjs`, which logs each request. Aiv programs are read for the hosts and headers of their contracts or tables, because the Kit sends nothing else. Learning is the billed size of lessons, help and documents, times the calls that carried it. I read every program for three questions: does "refused" come from a 404 alone, does the number of seconds come from an answer that says it is lagged, and is that answer kept out of steps 1 and 2.

**Known limits.** All agents run under one account of this machine, so an author could read a key. The audit looks for that. Each agent starts with about 65,600 tokens of the client: tools, skills and the instructions of this repository, which it is told to ignore. They are the same in all arms and are reported apart. The Kit's developers knew these services when they designed dev.12.
