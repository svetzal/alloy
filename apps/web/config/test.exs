import Config

# Configure your database
#
# The MIX_TEST_PARTITION environment variable can be used
# to provide built-in test partitioning in CI environment.
# Run `mix help test` for more information.
config :alloy, Alloy.Repo,
  username: System.get_env("DB_USER", System.get_env("USER", "postgres")),
  password: System.get_env("DB_PASSWORD", ""),
  hostname: System.get_env("DB_HOST", "localhost"),
  database: "alloy_test#{System.get_env("MIX_TEST_PARTITION")}",
  pool: Ecto.Adapters.SQL.Sandbox,
  pool_size: System.schedulers_online() * 2

# We don't run a server during test. If one is required,
# you can enable the server option below.
config :alloy, AlloyWeb.Endpoint,
  http: [ip: {127, 0, 0, 1}, port: 4002],
  secret_key_base: "UyN3PWVdONAFqZY+avDnmnnat8EFx9px9Chzvn1xgn1FOXzQP9k8FTQV0Zh741MW",
  server: false

# One project, "ledger", has a codebase to read. Tests say what the graph
# returns for it, so these folders do not exist.
config :alloy, Alloy.Codebases,
  graph: Alloy.GraphMock,
  catalogue_dir: "/test/catalogue",
  folders: %{"ledger" => "/test/codebases/ledger"}

# In test we don't send emails
config :alloy, Alloy.Mailer, adapter: Swoosh.Adapters.Test

# Disable swoosh api client as it is only required for production adapters
config :swoosh, :api_client, false

# Print only warnings and errors during test
config :logger, level: :warning

# Initialize plugs at runtime for faster test compilation
config :phoenix, :plug_init_mode, :runtime

# Enable helpful, but potentially expensive runtime checks
config :phoenix_live_view,
  enable_expensive_runtime_checks: true
