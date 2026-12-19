pub fn decide(stock: Int, amount: Int) -> Result(Int, Int) {
  case amount {
    n if n < 1 || n > 20 -> Error(13)
    n if n > stock -> Error(14)
    n -> Ok(stock - n)
  }
}
