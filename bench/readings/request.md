# Requests sent to the authors

Every author received one of these two messages, whole and unchanged. The stakeholder speaks Spanish in the trial. In English the three sentences say “I want the team to be able to approve expenses without depending on me”, “Nobody may approve their own” and “A manager should approve the big ones”.

## Written in Aiv

```text
Work only from this message. Do not use any tool, read any file or look anything up. Reply with one JSON object and nothing else.

A stakeholder says:
[1] "Quiero que la gente del equipo pueda aprobar gastos sin depender de mí."
[2] "Nadie puede aprobarse los suyos."
[3] "Los grandes, que los apruebe un responsable."

Write one function in Aiv that decides whether `who` may approve `expense` right now. You cannot ask questions. Decide whatever is missing yourself.

Types:
pub type Person { Person(name: String, manager: Bool) }
pub type Expense { Expense(author: String, amount: Int, approved: Bool) }

Aiv in one example. Rows are tried from top to bottom, the last row starts with _, each row is indented two spaces, results are True or False or a Bool expression. Operators: == != > >= < <= && || and ! for not.
main who:domain.Person expense:domain.Expense =
  condition -> result
  _ -> result

Reply exactly in this shape:
{"code": "<the function, starting with main>", "why": [{"part": "<a condition or a value you chose>", "from": "1, 2, 3 or assumed"}]}
Use "assumed" for anything the stakeholder did not say.
```

## Chosen from legal moves

```text
Work only from this message. Do not use any tool, read any file or look anything up. Reply with one line and nothing else.

A stakeholder says:
[1] "Quiero que la gente del equipo pueda aprobar gastos sin depender de mí."
[2] "Nadie puede aprobarse los suyos."
[3] "Los grandes, que los apruebe un responsable."

A compiler is deciding whether a person may approve an expense right now. It offers you every legal fact. You only pick. You cannot ask questions.
a the person wrote the expense
b the person did not write it
c the person is a manager
d the person is not a manager
e the expense is already approved
f the expense is not approved yet
g the amount is above N
h the amount is N or more
i the amount is below N

A move is one or more letters that must all hold, then Y (may approve) or N (may not). Write the number right after g, h or i. Moves are tried from left to right. The last move is *Y or *N for everything else. Separate moves with spaces.
Example of the format only: ci30Y *N
```
