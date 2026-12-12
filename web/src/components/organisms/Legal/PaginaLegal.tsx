import { ArticuloDeAyuda, idDeEncabezado } from '@/components/organisms/Ayuda/ArticuloDeAyuda';
import { MarcoDeLectura } from '@/components/organisms/Ayuda/MarcoDeLectura';
import { AnclaDeRiel, GrupoDeRiel } from '@/components/organisms/Documentos/riel';
import type { Articulo } from '@/content/ayuda/tipos';
import { DOCUMENTOS_LEGALES } from '@/content/legal';

/**
 * Un texto legal dentro del marco común de lectura (`MarcoDeLectura`), con las
 * secciones del documento en el riel.
 *
 * Lo comparten la versión pública (`/terminos`, `/privacidad`) y la de dentro de la aplicación
 * (`/main/legal/<slug>`): **un solo texto, dos marcos**. Dos copias del mismo contrato acaban
 * diciendo cosas distintas.
 */
export function PaginaLegal({
  documento,
  hrefDe,
  conAyuda = false,
}: {
  documento: Articulo;
  /** A dónde lleva cada documento en este marco. */
  hrefDe: (slug: string) => string;
  /** Dentro de la aplicación, el selector incluye también la Ayuda. */
  conAyuda?: boolean;
}) {
  const secciones = documento.bloques.flatMap((b) => (b.tipo === 'h2' ? [b.texto] : []));

  return (
    <MarcoDeLectura
      destinos={[
        ...(conAyuda ? [{ href: '/ayuda', etiqueta: 'Ayuda', activo: false }] : []),
        ...DOCUMENTOS_LEGALES.map((d) => ({
          href: hrefDe(d.slug),
          etiqueta: d.titulo,
          activo: d.slug === documento.slug,
        })),
      ]}
      tituloDelRiel="En esta página"
      riel={
        <GrupoDeRiel titulo="En esta página">
          {secciones.map((titulo) => (
            <AnclaDeRiel key={titulo} href={`#${idDeEncabezado(titulo)}`}>
              {titulo}
            </AnclaDeRiel>
          ))}
        </GrupoDeRiel>
      }
    >
      <ArticuloDeAyuda articulo={documento} />
    </MarcoDeLectura>
  );
}
