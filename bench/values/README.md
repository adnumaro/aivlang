# Values that a program computes once

`sh bench/values/check.sh` builds two programs with `bin/aivk` and measures them in one Erlang virtual machine. Set `AIVK` to use another Kit. It needs Erlang and takes about half a minute.

It prints the time of a use, without the time of the loop around it, for a value that is written out and for two that the program keeps. Then it prints the memory that a kept value takes when it holds another one, and the time of the first uses of 10,000 kept values.

Three runs on 24 December 2026, with OTP 29.0.6 on an Apple computer with 10 cores. It was compiling during the first two:

| Measure | Result |
|---|---|
| A use of a value that is written out | 1.0 to 1.1 ns |
| A use of a kept value | 22.8 to 30.1 ns |
| A dictionary of 53,696 bytes inside another kept value | adds 53,792 bytes |
| First uses of 10,000 small values, together | 9.6 to 11.0 ms |
| The first use of the last one | 0.7 to 0.8 µs |
| The longest first use | 324 to 409 µs |

Reading `persistent_term` with an atom as the key took 10 ns on the same computer, and with the key `{aiv_value, Module, Name}` it took 22 ns. Most of a use is the search for that key.

The time of a first use does not grow with the number of values that are already there. The longest one is a use that makes the table of all keys larger.
