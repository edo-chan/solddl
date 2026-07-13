CREATE SCHEMA swig_storage
WITH (
  namespace = 'swig.wallet.v1',
  storage_layout = 'erc7201'
);

CREATE TABLE counters (
  next_swig_id uint256 NOT NULL
);

CREATE TABLE swigs (
  swig_id uint256 PRIMARY KEY,
  exists bool NOT NULL,
  created_by address NOT NULL,
  created_at uint64 NOT NULL,
  next_role_id uint32 NOT NULL
);

CREATE TABLE roles (
  swig_id uint256,
  role_id uint32,
  exists bool NOT NULL,
  authority address NOT NULL,
  label string NULL,
  created_at uint64 NOT NULL,
  PRIMARY KEY (swig_id, role_id)
);

CREATE TABLE role_actions (
  swig_id uint256,
  role_id uint32,
  action_id uint32,
  exists bool NOT NULL,
  action_type uint16 NOT NULL,
  payload bytes NOT NULL,
  PRIMARY KEY (swig_id, role_id, action_id)
);
