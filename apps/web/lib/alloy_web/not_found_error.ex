defmodule AlloyWeb.NotFoundError do
  @moduledoc """
  Raised by a page that does not exist for the thing it was asked for. The
  endpoint answers with the app's normal "not found" response.
  """
  defexception message: "not found", plug_status: 404
end
