CREATE TABLE balances (
  account address PRIMARY KEY,
  amount uint256 NOT NULL
);

CREATE TABLE allowances (
  owner address,
  spender address,
  amount uint256 NOT NULL,
  PRIMARY KEY (owner, spender)
);

CREATE TABLE metadata (
  name string NOT NULL,
  symbol string NOT NULL,
  decimals uint8 NOT NULL
);

CREATE TABLE minters (
  account address PRIMARY KEY
) WITH (slot = 'example.token.v1.minters');
