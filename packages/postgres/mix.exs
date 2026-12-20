defmodule Aiv.Driver.MixProject do
  use Mix.Project

  def project do
    [
      app: :aiv_driver,
      version: "0.1.0",
      elixir: "~> 1.15",
      deps: [{:postgrex, "0.23.1"}, {:jason, "~> 1.4"}]
    ]
  end
end
