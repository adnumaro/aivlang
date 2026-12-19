defmodule Ledger do
  def step(state, id, expected, op, qty) do
    {available, reserved, shipped, returned, version, last_id, last_op, last_qty} = state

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
        balances =
          case op do
            1 -> {available - qty, reserved + qty, shipped, returned}
            2 -> {available + qty, reserved - qty, shipped, returned}
            3 -> {available, reserved - qty, shipped + qty, returned}
            4 -> {available, reserved, shipped - qty, returned + qty}
            5 -> {available + qty, reserved, shipped, returned - qty}
          end

        case balances do
          {a, r, s, t} when a >= 0 and r >= 0 and s >= 0 and t >= 0 ->
            {a, r, s, t, version + 1, id, op, qty, 0}

          _ ->
            Tuple.append(state, 14)
        end
    end
  end
end
