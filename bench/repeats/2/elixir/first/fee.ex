defmodule Fee do
  def fee(km, items, priority)
      when km in 0..500 and items in 1..50 and priority in 0..1 do
    subtotal = 275 + 12 * max(km - 5, 0) + 35 * max(items - 3, 0)
    min(subtotal, 2200) + 150 * priority
  end

  def fee(_, _, _), do: -1
end
