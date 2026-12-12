defmodule Alloy.Codebases.LocalSettings do
  @moduledoc """
  Reads the settings that say which folders on this machine hold the catalogue
  and the codebases. `config/runtime.exs` calls this at boot, in development
  only.
  """

  alias Alloy.Slug

  @doc """
  Turns the values of `ALLOY_CATALOGUE_DIR` and `ALLOY_LOCAL_CODEBASES` into the
  configuration of `Alloy.Codebases`.

  The second value is a comma separated list of `project-key=/absolute/path`
  pairs. Spaces around a key, a path or a comma are ignored, and so are blank
  entries. A value that is missing or blank sets nothing.

  Raises `ArgumentError`, with what to correct, when a pair cannot be read.

      iex> Alloy.Codebases.LocalSettings.parse!("/catalogue", "ledger=/code/ledger")
      [catalogue_dir: "/catalogue", folders: %{"ledger" => "/code/ledger"}]
  """
  @spec parse!(String.t() | nil, String.t() | nil) :: [
          catalogue_dir: String.t() | nil,
          folders: %{String.t() => String.t()}
        ]
  def parse!(catalogue_dir, codebases) do
    [catalogue_dir: catalogue_dir!(trimmed(catalogue_dir)), folders: folders!(trimmed(codebases))]
  end

  defp trimmed(value), do: String.trim(value || "")

  defp catalogue_dir!(""), do: nil
  defp catalogue_dir!(path), do: absolute!(path, "ALLOY_CATALOGUE_DIR")

  defp folders!(codebases) do
    codebases
    |> String.split(",")
    |> Enum.map(&String.trim/1)
    |> Enum.reject(&(&1 == ""))
    |> Enum.reduce(%{}, fn entry, folders ->
      {key, path} = pair!(entry)

      if Map.has_key?(folders, key) do
        raise ArgumentError, "ALLOY_LOCAL_CODEBASES names the project #{inspect(key)} twice."
      end

      Map.put(folders, key, path)
    end)
  end

  defp pair!(entry) do
    with [key, path] <- String.split(entry, "=", parts: 2),
         key = String.trim(key),
         true <- Slug.valid?(key) do
      {key, absolute!(String.trim(path), "ALLOY_LOCAL_CODEBASES")}
    else
      _ ->
        raise ArgumentError,
              "ALLOY_LOCAL_CODEBASES has the entry #{inspect(entry)}. " <>
                "Write each entry as project-key=/absolute/path, with commas between them."
    end
  end

  defp absolute!(path, variable) do
    if Path.type(path) == :absolute do
      path
    else
      raise ArgumentError,
            "#{variable} has the path #{inspect(path)}. Give an absolute path, which starts with a slash."
    end
  end
end
