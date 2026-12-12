defmodule Alloy.Graph do
  @moduledoc """
  What Alloy asks of the intent graph.

  `Alloy.Graph.Native` is the real one. Tests use a mock of this behaviour, so
  that they say what the library returned instead of building records for it to
  read.
  """

  alias Alloy.Graph.Native

  @doc """
  Reads how each intent of a catalogue stands in a repository, and which intents
  apply to it with nothing recorded about them. Both are folders on this machine.
  The error is a reason in plain words.
  """
  @callback read_codebase(catalogue_dir :: String.t(), repository_dir :: String.t()) ::
              {:ok, Native.codebase()} | {:error, String.t()}
end
