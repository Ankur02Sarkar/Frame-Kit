export class CliError extends Error {
  code: string;
  exitCode: number;
  hint?: string;
  constructor(code: string, message: string, exitCode = 1, hint?: string) {
    super(message);
    this.name = "CliError";
    this.code = code;
    this.exitCode = exitCode;
    this.hint = hint;
  }
}

export function rejected(message: string, hint?: string): CliError {
  return new CliError("validation_error", message, 1, hint);
}

export function missingComponent(message: string, hint?: string): CliError {
  return new CliError("component_missing", message, 2, hint);
}

export function notFound(message: string): CliError {
  return new CliError("not_found", message, 3);
}

export function disabledSkill(message: string): CliError {
  return new CliError("skill_disabled", message, 3);
}
