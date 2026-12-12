/**
 * Validación de proyecto: **reexportada desde commons**.
 *
 * La definición vive en `commons/organisms/CreateProjectForm/project-form.ts`
 * porque la comparten el organismo y las Server Actions de las dos zonas, y las
 * tres tienen que decir lo mismo. Estuvo copiada aquí y allí.
 *
 * Se reexporta en lugar de cambiar los imports de media zona: el nombre local
 * ya está en uso y la fuente única es lo que importaba.
 */
export {
  PROJECT_DESCRIPTION_MAX,
  PROJECT_NAME_MAX,
  PROJECT_NAME_MIN,
  type ProjectInput,
  validateProject,
} from '@praxis/commons';

/** Validación del perfil: solo el nombre. Los límites son los mismos que aplica la API. */
export const NAME_MIN = 1;
export const NAME_MAX = 80;

export interface ProfileInput {
  name: string;
}

export function validateProfile({ name }: ProfileInput): string | null {
  const value = name.trim();
  if (value.length < NAME_MIN) return 'El nombre no puede quedar vacío.';
  if (value.length > NAME_MAX) return `El nombre no puede superar ${NAME_MAX} caracteres.`;
  return null;
}
