/** Una cuenta vista desde la administración. Espejo de `GET /admin/users`. */
export interface AdminUser {
  id: string;
  email: string;
  name: string | null;
  isAdmin: boolean;
  suspended: boolean;
  createdAt: string;
  /** Cuántas organizaciones tiene. */
  organizations: number;
}

/** Una organización vista desde la administración. Espejo de `GET /admin/organizations`. */
export interface AdminOrganization {
  id: string;
  name: string;
  slug: string | null;
  createdAt: string;
  members: number;
  projects: number;
}

/** Los totales de la instalación. Espejo de `GET /admin/stats`. */
export interface AdminStats {
  users: number;
  organizations: number;
  projects: number;
  tasks: number;
  documents: number;
  messages: number;
  databaseBytes: number;
  online: number;
}

/** `4 ago 2026, 14:18` — fecha y hora. */
export function fechaYHora(iso: string): string {
  return new Date(iso).toLocaleString('es-MX', {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

/** Nombre de la cuenta, o el correo si aún no tiene. */
export function nombreDe(usuario: AdminUser): string {
  return usuario.name?.trim() || usuario.email;
}

/** `12,3 MB` — el tamaño de la base de datos, legible. */
export function bytesLegibles(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}
