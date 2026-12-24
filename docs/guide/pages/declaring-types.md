# Declaring types

In this guide we declare our own types: types with fields, types with alternatives and types that hold a value of any other type.

## Fields

We write the name of the type and then its fields. Each field has a name, a space and a type:

```aiv
Order(id String, total Int)
main!Print = Order(id: "a7", total: 30) |> label print
label order Order =
  let total = order.total
  f"The total is $total:d"
```

```output
The total is 30
```

To build an order, we give each field its value after a colon. To read a field, we write a dot and its name. As we saw in [Functions](functions.md#types), a function that reads a field has to name the type of its parameter.

Fields go by name, and their order does not matter. If a type has two or more fields, Aiv refuses values without names, because two of them could be swapped and nobody would notice:

```aiv
Ticket(from String, to String)
main!Print = Ticket("Lima", "Quito") |> label print
label ticket Ticket = ticket.from <> " to " <> ticket.to
```

```output
P009 · Write each field of Ticket(from String, to String) by name. Use field: value, or only a variable that has the field's name.
```

If a variable has the same name as the field, the name alone is enough:

```aiv
Ticket(from String, to String)
main!Print = "Lima", "Quito" |> ticket label print
ticket from to = Ticket(from, to)
label ticket Ticket = ticket.from <> " to " <> ticket.to
```

```output
Lima to Quito
```

## Changing a field

Values never change, so we build a new one from the old one. Two dots copy the fields that we do not mention:

```aiv
Order(id String, total Int, paid Bool)
main!Print = Order(id: "a7", total: 30, paid: False) |> pay label print
pay order = Order(..order, paid: True)
label order Order =
  order.paid -> order.id <> " is paid"
  _ -> order.id <> " is open"
```

```output
a7 is paid
```

## Alternatives

A type can also list alternatives, separated by `|`. Each one can hold values of its own:

```aiv
Payment = Cash | Card(String) | Transfer(bank String, days Int)
main!Print = print(label(Cash) <> ", " <> label(Card("4242")) <> ", " <> label(Transfer(bank: "Andes", days: 2)))
label payment = case payment
  Cash -> "cash"
  Card(digits) -> "card ending in " <> digits
  Transfer(bank, days) -> f"$bank in $days:d days"
```

```output
cash, card ending in 4242, Andes in 2 days
```

An alternative with a single value takes it alone, as in `Card("4242")`. With two or more values, each one needs a name.

Alternatives are the best tool we have against states that make no sense. An order that is open or paid could have a field `paid` and another one with the date of the payment, and then nothing stops an open order with a date. With alternatives that order cannot exist:

```aiv
Status = Open | Paid(on String)
Order(id String, status Status)
main!Print = Order(id: "a7", status: Paid("3 May")) |> label print
label order Order = case order.status
  Open -> order.id <> " is open"
  Paid(day) -> order.id <> " was paid on " <> day
```

```output
a7 was paid on 3 May
```

## A type for a role

Two strings can mean very different things. If each one has its own type, Aiv notices when we mix them up:

```aiv
User(String)
Room(String)
main!Print = print(greet(Room("12")) <> "!")
greet user = case user
  User(name) -> "Hello " <> name
```

```output
T001 · Expected User and found Room.
```

There is no way to give a second name to a type that exists. To tell a user from any other string, wrap it as we did here.

## A type that holds any other

A lowercase letter in parentheses stands for a type that we decide later. This box can hold a string or a number:

```aiv
Box(a) = Empty | Full(a)
main!Print = print(name(Full("Ada")) <> " and " <> count(Empty))
name box = case box
  Full(text) -> text
  Empty -> "nobody"
count box = case box
  Full(n) -> f"$n:d"
  Empty -> "nothing"
```

```output
Ada and nothing
```

Lists work like this. The type `List(a)` is the same for strings, numbers and orders, and the next guide is about going through them.

When a program has several files, there is one more thing to decide: who may build a value and look inside it. We come back to it in [Modules and permissions](modules-and-permissions.md#types-that-belong-to-a-module).
