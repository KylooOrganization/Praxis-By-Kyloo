/**
 * Errores de la API de Praxis. Ver `docs/system/API.md`.
 */

export type ApiErrorCode =
  | 'BAD_REQUEST'
  | 'UNAUTHORIZED'
  | 'FORBIDDEN'
  | 'NOT_FOUND'
  | 'CONFLICT'
  | 'UNPROCESSABLE_ENTITY'
  | 'INTERNAL_SERVER_ERROR'
  | 'BAD_GATEWAY'
  | 'HTTP_ERROR'
  /**
   * Código de dominio explícito, no derivado del status. Un 403 de
   * suspensión y un 403 de permiso normal se distinguen por esto —
   * `PROJECT_SUSPENDED_CODE` en `domain.ts` — y no por el mensaje.
   */
  | 'PROJECT_SUSPENDED'
  /**
   * 409 al cerrar un sprint con tareas sin resolver. `details.pending` trae la
   * lista, para preguntar por cada una (`docs/PLAN-SCRUM-KANBAN.md`, D6).
   */
  | 'SPRINT_HAS_PENDING_TASKS'
  /** 409 al guardar un documento que alguien cambió entre medias (PLAN-DOCUMENTOS, D4). */
  | 'DOCUMENT_CHANGED';

export interface ApiEnvelopeError {
  error: {
    code: ApiErrorCode;
    message: string;
    details?: unknown;
  };
}

/** Respuesta de listados paginados: `{ items, total }` */
export interface Paginated<T> {
  items: T[];
  total: number;
}

/**
 * Error de negocio devuelto por el gateway.
 * Conserva el status HTTP y el código del sobre para que quien llama pueda
 * decidir sin volver a parsear nada.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly code: ApiErrorCode;
  readonly details: unknown;

  constructor(status: number, code: ApiErrorCode, message: string, details?: unknown) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.details = details;
  }

  /**
   * Mensajes de validación de class-validator.
   * El gateway los deja en `details.errors` y pone "Validation failed" en `message`.
   */
  get validationErrors(): string[] {
    const details = this.details;
    if (details && typeof details === 'object' && 'errors' in details) {
      const errors = (details as { errors: unknown }).errors;
      if (Array.isArray(errors)) {
        return errors.filter((e): e is string => typeof e === 'string');
      }
    }
    return [];
  }
}

/**
 * Lee una respuesta de la API.
 *
 * La API de Praxis responde con el recurso a pelo (`200 { ... }`) y los errores con
 * `{ "error": { "code", "message", "details"? } }`. Lanza `ApiError` en cualquier
 * respuesta que no sea 2xx, y en un cuerpo que no sea JSON.
 */
export async function unwrapEnvelope<T>(response: Response): Promise<T> {
  if (response.status === 204) return undefined as T;

  let payload: unknown;
  try {
    payload = await response.json();
  } catch {
    throw new ApiError(
      response.status,
      response.ok ? 'BAD_GATEWAY' : 'HTTP_ERROR',
      'El servidor devolvió una respuesta que no es JSON.',
    );
  }

  if (!response.ok) {
    const error = (payload as { error?: { code?: string; message?: string; details?: unknown } })
      ?.error;
    throw new ApiError(
      response.status,
      (error?.code as ApiErrorCode) ?? 'HTTP_ERROR',
      error?.message ?? 'Error desconocido del servidor.',
      error?.details,
    );
  }

  return payload as T;
}
