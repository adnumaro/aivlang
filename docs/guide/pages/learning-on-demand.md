# Learning the language on demand

In this guide we ask the Kit about the language and about a program. No model has been trained on Aiv, so an agent learns it while it works. It does not have to read all of this documentation first. It asks for the part that it needs.

We use this small shop. The module `price` calculates, and `main` writes the bill. Nobody uses the module `tax` yet:

```forms
aivk form modules/main exports=bill,main imports=aiv/console,price calls=price.discount,price.total grants=Print
aivk form modules/price exports=discount,total
aivk form modules/tax exports=add
```

```aiv price
total seats = seats * 8
discount total member =
  member && total > 20 -> total - 5
  _ -> total
```

```aiv tax
add total = total + total / 5
```

```aiv main
main!Print = 3, True |> bill print
bill seats member = seats |> price.total price.discount(member) label
label total = f"$total:d euros"
```

## One topic

`aivk teach` explains one topic in a few lines, usually with an example. You can ask for several at once:

```run
aivk teach --loops=list --conditions=guard
```

```output
sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(rest,total+x)
abs n =
  n < 0 -> 0 - n
  _ -> n
```

If there is no lesson with one of the names, you still get the others. The last line says which one is missing, and the command fails:

```run
aivk teach --string --number
```

```output
greet name = f"Hello, $name!"
C001 · There is no lesson --number. aivk teach lists them all.
```

`aivk teach` without a topic lists them all, by kind of program. A program that reads JSON, for example, has the line `JSON input: worker field array · decode items object kind size presence batch`. Ask first for the names before the dot, together with `--syntax` and `--library`, which the first line of the list names for every program:

```run
aivk teach --syntax --library --worker --field --array
```

```output
One call is f(x). …
...
sum xs n = case xs
  [] -> #{total:n}
  [x, ..rest] -> step(rest,n,x@value(-1))
step rest n v =
  v < 0 -> #{error:"invalid"}
  _ -> sum(rest,n+v)
```

`--syntax` has the rules of the whole syntax on one screen, and `--library` the modules that come with Aiv.

These lessons are part of `aivk`, so they always describe the version that you are using.

## The functions of Aiv

The functions that come with Aiv are in modules. `aivk teach --library` lists the modules, with what each one is for. With a name it prints the functions of that module, with their types:

```run
aivk teach --library=dict
```

```output
aiv/dict · finds a value by its key, and counts different values. See --dict
dict.delete(Dict(a,b),a)->Dict(a,b)
dict.get(Dict(a,b),a)->Result(b,Nil)
dict.insert(Dict(a,b),a,b)->Dict(a,b)
dict.new->Dict(a,b)
dict.size(Dict(a,b))->Int
If the contract should allow it: aivk form modules/MODULE imports+=aiv/dict
```

You can name several, as in `--library=dict,text`. For the functions of your own project see [Finding a function](#finding-a-function).

## The meaning of a message

Every error message of the Kit starts with a code. This command explains it, and it works outside a project too:

```run
aivk teach --error T006
```

```output
Aiv Kit {{version}} · T006
A call to itself gets the same values that led to it, so it takes the same row again and never ends. Pass the tail of the list, as in [x, ..rest] -> x + sum(rest), or change the number that a row compares. Definitions that always use each other never give a value. Remove one use, or let a parameter of a function decide about it. A definition without parameters takes the same rows each time, so a condition in it does not help. Remove one use there.
```

## One function

If you name a function, the Kit prints what you need to write its body, and nothing about the rest of the program:

```run
aivk teach main.bill shop
```

```output
bill seats Int member Bool->String
Body only. A declaration without parameters is a value. With effects write ().
name,n |> f"$0 $1:d" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.
label(Int)->String
price.discount(Int,Bool)->Int
price.total(Int)->Int
```

The first line has the parameters with their types, and the result. The last ones are the functions that `bill` is allowed to call. The answer stays as short when the program has a hundred more modules, as long as this function does not use them.

## Finding a function

`aivk discover` looks for functions by their types. Here we ask what `bill` can do with an `Int` to get another `Int`:

```run
aivk discover main.bill shop --args Int --to Int
```

```output
price.total(Int)->Int
```

We can also start from a parameter. This looks for every function that accepts `member`:

```run
aivk discover main.bill shop --from member
```

```output
price.discount(Int,Bool)->Int
```

It lists only what `bill` may call. If the answer is `none`, there is no such function within its permissions:

```run
aivk discover main.bill shop --args String
```

```output
none
```

If you know the name, ask for it with `--name`. Without a match in `main` and its imports, this looks in the other modules of the project too, and says what is missing:

```run
aivk discover main.bill shop --name add
```

```output
tax.add(Int)->Int
main does not import tax.
If the contract should allow it: aivk form modules/main imports+=tax
```

It leaves out a function that `bill` could not call even with the import: a private one, one with an effect that `bill` lacks, or one whose module uses `main`.

A search by type cannot know what a function means, so read its name and its body before you use it.

## What is there

`aivk describe` tells what a function takes, what it does and who calls it:

```run
aivk describe main.bill shop
```

```output
public main.bill(seats Int,member Bool) -> String
Pure
Calls main.label,price.discount,price.total
Called by main.main
```

`aivk context` does the same for a whole module. After the `!` are the effects:

```run
aivk context main shop
```

```output
main · direct grants {"Print"}
Local functions
  main.bill  fn(Int, Bool) -> String ! {}
  main.label  fn(Int) -> String ! {}
  main.main  fn() -> String ! {Print}
Available operations
  price.discount  fn(Int, Bool) -> Int ! {}
  price.total  fn(Int) -> Int ! {}
  print  fn(String) -> String ! {Print}
```

Neither of them prints any source code. To read the body of one function, with the permissions of its module, use `aivk focus main.bill shop`.
