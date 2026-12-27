/// A day of the calendar, without a time and without a place. A form reads only days that
/// exist. A program can write any three numbers, and a browser shows nothing for the 30th of
/// February.
pub type Day {
  Day(year: Int, month: Int, day: Int)
}
