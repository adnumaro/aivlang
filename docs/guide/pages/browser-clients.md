# Browser clients

@kit javascript

In this guide we compile an Aiv program to JavaScript, so that it runs in a browser or in Node.js.

> **Experiment.** This target works for programs that only compute. It has one larger example, a task list, and no product uses it.

## Another Kit

The usual `aivk` compiles for Erlang only. From the repository of Aiv, this command builds one that also writes JavaScript:

```sh
just javascript-kit
```

It leaves the new program in `bin/javascript/aivk`, next to the other one. In this guide `aivk` stands for that one.

## A program for the browser

A client is pure. It has no grants, and it does not import any module of Aiv. Other code draws the page and stores data, and calls our functions to know what to do. Here is a small shopping cart:

```forms
aivk form modules/main exports=add,empty,main
```

```aiv main
Cart(seats Int, total Int)
main = Nil
empty = Cart(seats: 0, total: 0)
add cart Cart n =
  cart.seats + n <= 8 -> Cart(seats: cart.seats + n, total: (cart.seats + n) * 8)
  _ -> cart
```

```run
aivk build shop --target javascript
ls shop/build/js
```

```output
Built JavaScript · shop/build/js
aiv-runtime.mjs
aiv-value.mjs
LICENCE
main.mjs
```

Each module of the program becomes a file that JavaScript can import. `aiv-runtime.mjs` holds the few things that they all need, and it does not depend on any package. `aiv-value.mjs` keeps the values that the program [computes once](what-is-computed-and-when.md#on-the-other-targets). A program without such a value does not have this file.

We can try it with Node.js. A value without parameters, such as `empty`, is a function in JavaScript:

```run
cat > try.mjs <<'END'
import { add, empty } from "./shop/build/js/main.mjs";
const cart = add(empty(), 3);
console.log(cart.seats, cart.total);
console.log(add(cart, 6).seats);
END
node try.mjs
```

```output
3 24
3
```

The second line is still 3, because nine seats are too many and `add` gives back the cart as it was. The same rule runs on the server and in the browser, and nobody had to write it twice.

The client [computes a value once](what-is-computed-and-when.md#on-the-other-targets), so each call of `empty()` gives the same object. JavaScript could change that object, and then every later use would see the change. If you want to change the object, copy it and change the copy.

## What is different

A program that prints or reads the clock is refused:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
```

```aiv main
main!Print = print("Hello")
```

```run
aivk build shop --target javascript
```

```output
J001 · Client module main must use only pure project modules without grants or aiv/ imports.
```

Integers have a limit in JavaScript. Aiv refuses a number in the source that would lose precision:

```forms
aivk form modules/main exports=main
```

```aiv main
main = 9_007_199_254_740_993
```

```run
aivk build shop --target javascript
```

```output
J002 · This integer exceeds JavaScript's safe precision.
  src/main.aivl:1:8
  | main = 9_007_199_254_740_993
  |        ^
```

It cannot check the numbers that appear while the program runs. If a sum can grow beyond 9,007,199,254,740,991, the result in the browser is not exact, and the one on Erlang is.

Every other number behaves as on Erlang. A `Float` that gets too large throws an `Error`, and `0.0` and `-0.0` are two values. A program that needs this has one more file, `aiv-number.mjs`.

A function can call itself as its last step without end, as in a loop. Any other call that waits for another one needs room on the stack of JavaScript, also when two functions call each other as their last step. In Node.js 22, two functions that do this 100,000 times stop with a `RangeError`, and on Erlang they end.

Everybody who opens the page can read the whole client, including its private functions and constants. Do not put anything secret in it.

The Kit does not make the JavaScript small. A decision has about 630 bytes for each row, most of them spaces, so one with 4,900 rows is a file of 3 MB.

## A complete page

The folder `examples/savia` of the repository has a task list that runs in the browser without a server. Its model, its view and its rules are in Aiv. A small adapter turns the view into HTML and stores the tasks in the browser. `just savia` builds it as a single file, and needs Node.js and npm.

@checks just javascript-check, just savia-check, tools/cli/tests/javascript.rs
