defmodule Ledger do
  def step(state, id, expected, op, qty) do
    {_, _, _, _, version, last_id, last_op, last_qty} = state

    cond do
      id <= 0 or expected < 0 or op not in 1..5 or qty not in 1..1000 ->
        Tuple.append(state, 10)

      id == last_id ->
        retry = op == last_op and qty == last_qty and expected == version - 1
        Tuple.append(state, if(retry, do: 1, else: 11))

      id < last_id ->
        Tuple.append(state, 12)

      expected != version ->
        Tuple.append(state, 13)

      true ->
        move(state, id, op, qty)
    end
  end

  defp move(state, id, op, qty) do
    {available, reserved, shipped, returned, version, _, _, _} = state

    {a, r, s, t} =
      case op do
        1 -> {available - qty, reserved + qty, shipped, returned}
        2 -> {available + qty, reserved - qty, shipped, returned}
        3 -> {available, reserved - qty, shipped + qty, returned}
        4 -> {available, reserved, shipped - qty, returned + qty}
        5 -> {available + qty, reserved, shipped, returned - qty}
      end

    if a < 0 or r < 0 or s < 0 or t < 0 do
      Tuple.append(state, 14)
    else
      {a, r, s, t, version + 1, id, op, qty, 0}
    end
  end
end
