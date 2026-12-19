defmodule Workflow do
  @empty %{
    version: 0,
    publication: {0, 0, 0},
    editors: MapSet.new(),
    nodes: %{},
    requests: %{}
  }

  def run(events) do
    {observations, _projects} = Enum.map_reduce(events, %{}, &process/2)
    observations
  end

  defp process({id, actor, request, op, a, b, c, expected} = event, projects) do
    project = Map.get(projects, id, @empty)
    key = {actor, request}

    cond do
      op == 5 ->
        {observe(project, 0), projects}

      actor != 1 and (op not in [2, 3] or not MapSet.member?(project.editors, actor)) ->
        {observe(project, 10), projects}

      true ->
        case Map.fetch(project.requests, key) do
          {:ok, {^event, original}} ->
            {original, projects}

          {:ok, _} ->
            {observe(project, 11), projects}

          :error when expected != project.version ->
            {observe(project, 12), projects}

          :error ->
            candidate = %{project | version: project.version + 1}

            case mutate(candidate, op, a, b, c) do
              {:ok, updated} ->
                result = observe(updated, 0)
                requests = Map.put(updated.requests, key, {event, result})
                {result, Map.put(projects, id, %{updated | requests: requests})}

              {:error, code} ->
                {observe(project, code), projects}
            end
        end
    end
  end

  defp observe(%{version: draft, publication: {published, score, count}}, code) do
    {code, draft, published, score, count}
  end

  defp mutate(project, 1, editor, enabled, _) do
    editors =
      if enabled == 1 do
        MapSet.put(project.editors, editor)
      else
        MapSet.delete(project.editors, editor)
      end

    {:ok, %{project | editors: editors}}
  end

  defp mutate(project, 2, id, delta, successor) do
    {:ok, %{project | nodes: Map.put(project.nodes, id, {delta, successor})}}
  end

  defp mutate(project, 3, id, _, _) do
    if Map.has_key?(project.nodes, id) do
      {:ok, %{project | nodes: Map.delete(project.nodes, id)}}
    else
      {:error, 13}
    end
  end

  defp mutate(project, 4, start, _, _) do
    with {:ok, score, count} <- walk(project.nodes, start, MapSet.new(), 0) do
      {:ok, %{project | publication: {project.version, score, count}}}
    end
  end

  defp walk(_nodes, 0, seen, score), do: {:ok, score, MapSet.size(seen)}

  defp walk(nodes, id, seen, score) do
    if MapSet.member?(seen, id) do
      {:error, 14}
    else
      case Map.fetch(nodes, id) do
        :error -> {:error, 13}
        {:ok, {delta, next}} -> walk(nodes, next, MapSet.put(seen, id), score + delta)
      end
    end
  end
end
