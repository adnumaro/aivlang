defmodule Ledger do
  def step(state, id, expected, op, qty) do
    {available, reserved, shipped, returned, version, last_id, last_op, last_qty} = state

    cond do
      id <= 0 or expected < 0 or op < 1 or op > 6 or qty < 1 or qty > 1000 ->
        unchanged(state, 10)

      id == last_id ->
        if op == last_op and qty == last_qty and expected == version - 1 do
          unchanged(state, 1)
        else
          unchanged(state, 11)
        end

      id < last_id ->
        unchanged(state, 12)

      expected != version ->
        unchanged(state, 13)

      op == 6 and rem(qty, 3) != 0 ->
        unchanged(state, 15)

      true ->
        case move(available, reserved, shipped, returned, op, qty) do
          {a, r, s, t} -> {a, r, s, t, version + 1, id, op, qty, 0}
          14 -> unchanged(state, 14)
        end
    end
  end

  defp unchanged({a, r, s, t, version, id, op, qty}, code) do
    {a, r, s, t, version, id, op, qty, code}
  end

  defp move(a, r, s, t, 1, q) when a >= q, do: {a - q, r + q, s, t}
  defp move(a, r, s, t, 2, q) when r >= q, do: {a + q, r - q, s, t}
  defp move(a, r, s, t, 3, q) when r >= q, do: {a, r - q, s + q, t}
  defp move(a, r, s, t, 4, q) when s >= q, do: {a, r, s - q, t + q}
  defp move(a, r, s, t, 5, q) when t >= q, do: {a + q, r, s, t - q}
  defp move(a, r, s, t, 6, q) when a >= q, do: {a - q, r, s + q, t}
  defp move(_, _, _, _, _, _), do: 14
end
