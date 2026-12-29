# Values that a program computes once

`sh bench/values/check.sh` builds two programs with `bin/aivk` and measures them in one Erlang virtual machine. Set `AIVK` to use another Kit. It needs Erlang and takes about half a minute.

It prints the time of a use, without the time of the loop around it, for a value that is written out and for two that the program keeps. Then it prints the memory that a kept value takes when it holds another one, and the time of the first uses of 10,000 kept values.

Two runs on 24 December 2026, with OTP 29.0.6 on an Apple computer with 10 cores that was compiling at the same time:

| Measure | Result |
|---|---|
| A use of a value that is written out | 1.1 to 1.2 ns |
| A use of a kept value | 24.5 to 29.1 ns |
| A dictionary of 53,696 bytes inside another kept value | adds 53,792 bytes |
| First uses of 10,000 small values, together | 39.3 to 40.4 ms |
| The first use of the last one | 3.6 to 4.0 µs |
| The longest first use | 353 to 508 µs |

With 0.3.0-dev.25 the first uses took 9.6 to 11.0 ms together, and a use of a kept value took 22.8 to 30.1 ns. In that version the process that needed the value computed it. Now each first use starts a process, so that no other one computes the same value.

Reading `persistent_term` with an atom as the key took 10 ns on the same computer, and with the key `{aiv_value, Module, Name}` it took 22 ns. Most of a use is the search for that key.

The time of a first use does not grow with the number of values that are already there. We have not looked at what the longest one waits for.
