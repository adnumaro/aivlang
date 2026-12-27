# Cost and authorship

These assumptions are about who writes a program in Aiv and how much work it takes. They are the reason for the project, and none of them is settled.

## One person can direct a whole product

**What we assume.** One person can lead a product from the first idea to its repairs without writing or reviewing code.

**Why we think so.** The Kit turns many questions about code into questions about behavior. It asks which cases a rule should accept, and it shows what an approved change adds to a program. A person can answer that without reading the source.

**What we have seen so far.** Agents have written small programs and some larger examples. No trial has covered a whole product.

**What would settle it.** Somebody who does not program asks for a feature, answers the questions about it, sees what was delivered, reports a problem and confirms its repair. The trial fails if they have to read a technical message or correct a line.

## A change takes less work than in another language

**What we assume.** An agent delivers a correct change with less total work in Aiv than in another language with a good library.

**Why we think so.** The programs are short, the Kit finds many mistakes before anything runs, and the messages say what to write instead.

**What we have seen so far.** The trials that we have do not support it. In the latest one, agents that had never seen Aiv wrote a program that uses three public services. All of them delivered the right output, in Aiv and in TypeScript. Those who used Aiv needed about five times as many input tokens, and roughly between a sixth and a third of those went into learning the language. If we also count the agents that approved the contracts, an accepted program in Aiv cost about seven times as many. The model already knew TypeScript. In earlier trials with small programs, Aiv needed more text than Go and Python, and about the same as Gleam when both had the same library.

**What would settle it.** Give new tasks to agents that have not seen them, in Aiv and in another language with an equally good library. Count everything for each accepted change: lessons, failed attempts, repairs and tools.

## A model trained on Aiv would write it at a much lower cost

This one is our example in [What counts as an assumption](what-counts-as-an-assumption.md#how-we-write-an-assumption). Nobody has trained a model on Aiv.

## One way to write each thing helps the author

**What we assume.** An agent makes fewer mistakes when the language accepts a single way to write each thing.

**Why we think so.** There is less to choose and less to learn. Every example that an agent sees looks like the program that it has to write.

**What we have seen so far.** The Kit corrects many of the other ways itself, calls inside calls among them. No agent has tried this version. Our latest trial used a version that refused those ways and showed the accepted one. In it, three agents began with calls inside calls. Each corrected that after one or two more checks. Nobody has compared agents that work like this with agents that can choose.

**What would settle it.** The same tasks for two groups, one with a single way and one with several, counting the mistakes and the repairs of each.

## Named parts prevent mistakes with brackets

**What we assume.** An agent makes fewer mistakes with closing brackets when a [view names its parts](html-pages.md#a-name-for-each-part) and has one chain or one call in each row. An agent that nests them reads [what the build rewrote](repairing-a-project.md#what-the-kit-corrects-itself) and writes its next view with names.

**Why we think so.** Few brackets are open at once, and none closes far from where it opened.

**What we have seen so far.** We counted the brackets of the views in the example projects of the repository before and after we wrote them this way. Less than half of them are left, and at most three are open at once in place of nine. Two agents that wrote a site and a service in the nested way made no mistake with a bracket.

**What would settle it.** The same views written by two groups of agents, one nested and one with named parts, counting the wrong brackets and the checks until the program was accepted. For the second part, the views that an agent writes after a build has rewritten its first one.

## Learning on demand takes less reading

**What we assume.** An agent that asks for each lesson when it needs it reads less in all than one that reads a manual first.

**Why we think so.** Most tasks use a small part of the language.

**What we have seen so far.** In our latest trial, new agents did not stay with the lessons. They also opened documents of the repository, such as its README and chapters about research, and that took between two and nine times as much reading as the lessons. One of them searched and read only parts, and delivered the same result as one that read whole files. We have not compared them with agents that read a manual first.

**What would settle it.** The same tasks with both ways of learning, counting all that was read until the change was accepted.

## A small change stays small in a large program

**What we assume.** What an agent has to read for one change does not grow with the program.

**Why we think so.** The Kit describes one operation with its types and its permissions, so the agent does not need the other files.

**What we have seen so far.** For one change to a rule, the Kit gave the same short description in a project with 3 modules and in one with 67. We do not know what a new agent would read besides that, or whether it would miss something.

**What would settle it.** The same change in a small and in a large program, made by agents that see neither beforehand, recording every file that they open and every rule or permission of the program that they overlook.
