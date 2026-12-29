# aiv/day

A day of the calendar.

It has a year, a month and a day, and neither a time nor a place. A field of an act or of [a page](a-site.md#the-state-of-a-page) can have this type, and `html.date` is the control for it.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/day grants=Print
```

```aiv
main!Print = Day(year: 2026, month: 12, day: 31) |> written print
written on Day =
  year = on.year
  month = on.month
  f"$year:d, month $month:d"
```

```output
2026, month 12
```

## Types

### Day

A year, a month from 1 to 12 and a day from 1 to 31.

A form gives a program only days that exist, so nobody can send the 30th of February. A program can write any three numbers, and Aiv does not check them.
