export interface Schema {
  tables: TableDefinition[];
}

export interface TableDefinition {
  name: string;
  columns: ColumnDefinition[];
  primaryKey: string[];
  options: Record<string, string>;
}

export interface ColumnDefinition {
  name: string;
  type: SolidityType;
  primaryKey: boolean;
  notNull: boolean;
}

export interface SolidityType {
  source: string;
  solidity: string;
}

export class DdlError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "DdlError";
  }
}
