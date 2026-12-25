# aiv/machine

@kit native

Direct access to the memory and the kernel on Linux ARM64.

This module works only with the Kit for [Linux ARM64](linux-arm64.md). A program with it does not run on Erlang.

> **Danger.** With the grant `Machine`, a program can read and write any address of its process and make any call to the kernel. Aiv does not check addresses, sizes or who owns what. A mistake can stop the program or damage its data.

This program asks the kernel for the number of its process:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/machine grants=Machine,Print
```

```aiv main
main!Machine,Print =
  id = machine.sys(172, 0, 0, 0, 0, 0, 0)
  id > 0 -> print("The kernel answered")
  _ -> print("Something is wrong")
```

```run
aivk build shop --target aarch64-linux --freestanding
docker run --rm --platform linux/arm64 -v "$PWD/shop/build:/app" postgres:19-alpine /app/main.elf
```

```output
Built Linux ARM64 · shop/build/main.elf
The kernel answered
```

If `main` returns an `Int`, it is the exit status of the program. Without this grant a program that ends has the status 0, whatever `main` returns.

An address is an `Int`. In a program with this grant, a `Float` has 32 bits and not 64.

## Functions

### alloc

Reserves a number of bytes and returns their address.

The size is rounded up to a multiple of eight. A process has 128 MiB in all.

### base

Returns the address where the memory of the program begins.

### bf16

Reads a number in the format BF16.

### bf16_block

Multiplies two blocks of 128 numbers in pairs and adds the results. The first block is in BF16 and the second in 32 bits.

### byte

Reads one byte.

### copy

Copies a number of bytes from the second address to the first.

### dot_bf16

Multiplies two rows of numbers in pairs and adds the results. The first row is in BF16 and the second in 32 bits.

### dot_f32

Multiplies two rows of 32-bit numbers in pairs and adds the results.

### dump

Writes a JSON value as a string.

### f32

Reads a 32-bit number.

### f32_block

Does the same as `dot_f32` for blocks of 128 numbers.

### f32_block64

Does the same as `dot_f32` for blocks of 64 numbers.

### float

Turns an `Int` into a `Float`.

### from_bits

Reads the bits of an `Int` as a `Float`.

### load

Reads an integer of eight bytes.

### mark

Returns the current end of the reserved memory.

Pass it to `reset` later to give back everything that was reserved since then.

### parse

Reads a JSON value from a string.

If the string is not valid JSON, the result is `null`. You cannot tell it from a `null` that was written there.

### ptr

Returns the address of a string.

### put

Writes one byte.

### put_f32

Writes a 32-bit number.

### reset

Gives back the memory that was reserved after a mark.

Values that live there are lost.

### sqrt

Calculates a square root.

### stack

Returns the address of the stack when the program started.

### store

Writes an integer of eight bytes.

### str

Treats an address as a string.

It has to be the address of a string as Aiv keeps it: eight bytes with its length, then the text in UTF-8 and a zero byte. `ptr` gives such an address. Nothing is copied or checked.

### sys

Makes a call to the Linux kernel, with its number and six arguments.

The result is what the kernel returns. A negative number is an error.

### to_bits

Returns the bits of a `Float` as an `Int`.

### trunc

Turns a `Float` into an `Int` without its fraction.

### weighted_sum64

Adds several rows of 64 numbers, each multiplied by its weight, and writes the result to the first address.
