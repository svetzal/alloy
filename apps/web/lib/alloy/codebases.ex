defmodule Alloy.Codebases do
  @moduledoc """
  The Codebases context: how a project's code stands against the engineering
  intents, and which of those that apply to it have neither a decision nor a
  check.

  Today it reads folders on the machine that Alloy runs on, so it is for local
  use only. The folders come from configuration and never from a request: a
  project's key selects an entry. With no entry for a project, or no catalogue,
  there is nothing to read and the web app does not offer the page. See
  `Alloy.Codebases.LocalSettings`.

  Nothing is stored and nothing is written. How an intent stands is worked out
  by the graph library, behind `Alloy.Graph`.
  """

  alias Alloy.Graph.Native
  alias Alloy.Projects.Project

  @doc """
  Returns `true` when this machine is configured to read the project's code.
  """
  @spec configured?(Project.t()) :: boolean()
  def configured?(%Project{} = project), do: match?({:ok, _, _}, folders(project))

  @doc """
  Reads how each intent stands in the project's code now.

  The error is a reason in plain words, ready to show.
  """
  @spec read(Project.t()) :: {:ok, Native.codebase()} | {:error, String.t()}
  def read(%Project{} = project) do
    case folders(project) do
      {:ok, catalogue_dir, repository_dir} ->
        settings()[:graph].read_codebase(catalogue_dir, repository_dir)

      :error ->
        {:error, "Alloy is not set up to read this project's code."}
    end
  end

  defp folders(%Project{key: key}) do
    case {settings()[:catalogue_dir], settings()[:folders]} do
      {catalogue_dir, %{^key => repository_dir}} when is_binary(catalogue_dir) ->
        {:ok, catalogue_dir, repository_dir}

      _ ->
        :error
    end
  end

  defp settings, do: Application.fetch_env!(:alloy, __MODULE__)
end
