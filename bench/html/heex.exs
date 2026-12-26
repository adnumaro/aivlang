# The rows of time.aivl with the templates of Phoenix LiveView, which are compiled.
# elixir -pa EBIN ... heex.exs, with the ebin folders of phoenix_live_view, phoenix_html,
# phoenix_template, phoenix, plug, plug_crypto and telemetry.
defmodule Table do
  use Phoenix.Component
  def page(assigns) do
    ~H"""
    <!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>T</title></head><body><main><table><thead><tr><th>Id</th><th>Name</th><th>Mail</th><th>Total</th></tr></thead><tbody><tr :for={n <- @rows} class="row"><td>{Integer.to_string(n)}</td><td><a href={"/people/" <> Integer.to_string(n)}>{"Name <" <> Integer.to_string(n) <> "> & Co"}</a></td><td>{"person" <> Integer.to_string(n) <> "@example.org"}</td><td>12.50</td></tr></tbody></table></main></body></html>
    """
  end
end
for count <- [5000, 20000] do
  rows = Enum.to_list(count..1//-1)
  run = fn -> Table.page(%{rows: rows, __changed__: nil}) |> Phoenix.HTML.Safe.to_iodata() |> IO.iodata_to_binary() end
  times = for _ <- 1..5 do :erlang.garbage_collect(); elem(:timer.tc(run), 0) end
  IO.puts("heex #{count} rows - #{byte_size(run.())} bytes - median #{Enum.at(Enum.sort(times), 2) / 1000} ms")
end
