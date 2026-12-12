import { ARTICULOS, CATEGORIAS } from '@/content/ayuda/articulos';
import type { Bloque } from '@/content/ayuda/tipos';
import { DOCUMENTOS_LEGALES } from '@/content/legal';
import type { ReactNode } from 'react';
import { MarcoDeLectura } from './MarcoDeLectura';
import { type EntradaDeIndice, IndiceDeAyuda } from './IndiceDeAyuda';

/** El texto de un bloque, sin marcas, para que el buscador mire dentro de los artículos. */
function textoDe(bloque: Bloque): string {
  switch (bloque.tipo) {
    case 'h2':
    case 'p':
    case 'consejo':
    case 'aviso':
      return bloque.texto;
    case 'lista':
    case 'pasos':
      return bloque.items.join(' ');
    case 'tabla':
      return [...bloque.cabecera, ...bloque.filas.flat()].join(' ');
  }
}

const ENTRADAS: EntradaDeIndice[] = ARTICULOS.map((a) => ({
  slug: a.slug,
  titulo: a.titulo,
  resumen: a.resumen,
  categoria: a.categoria,
  texto: a.bloques
    .map(textoDe)
    .join(' ')
    .replace(/[*`]|\]\([^)]*\)|\[/g, ''),
}));

/**
 * El marco de la ayuda: índice a la izquierda y el contenido a la derecha.
 *
 * En pantallas estrechas el índice se pliega en un desplegable encima del
 * contenido, que es donde se espera encontrarlo sin ocupar media pantalla.
 */
export function AyudaShell({ activo, children }: { activo?: string; children: ReactNode }) {
  return (
    <MarcoDeLectura
      destinos={[
        { href: '/ayuda', etiqueta: 'Ayuda', activo: true },
        ...DOCUMENTOS_LEGALES.map((d) => ({
          href: `/main/legal/${d.slug}`,
          etiqueta: d.titulo,
          activo: false,
        })),
      ]}
      tituloDelRiel="Índice de la ayuda"
      riel={
        <IndiceDeAyuda
          entradas={ENTRADAS}
          categorias={CATEGORIAS.map((c) => c.nombre)}
          activo={activo}
        />
      }
    >
      {children}
    </MarcoDeLectura>
  );
}
