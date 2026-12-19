defmodule Fee do
  def fee(km, items, priority)
      when km < 0 or km > 500 or items < 1 or items > 50 or
             (priority != 0 and priority != 1),
      do: -1

  def fee(km, items, priority) do
    subtotal = 275 + 12 * max(km - 5, 0) + 35 * max(items - 3, 0)
    min(subtotal, 2200) + 150 * priority
  end
end
