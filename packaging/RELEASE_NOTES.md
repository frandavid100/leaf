## Leaf 0.1.0-alpha.46 — WordCraft 0.22 and smoother typing in long documents

- The WordCraft engine moves from 0.17.0 to 0.22.0, with better ODT and DOCX fidelity, table pagination and saving to network folders. Leaf keeps its own ODT preservation and typed quotes in Replace.
- New documents use the embedded Inter font. Words pasted right after a full stop get a space before them, and Format Painter copies paragraph formatting only from a caret, a whole paragraph or several.
- The Review panel, Outline and page thumbnails now refresh once typing pauses instead of after every keystroke. With Review open in a long document, the work done between keystrokes dropped to about a seventh.
- Fields, cross-references and the table of contents are recomputed on a background thread after a typing pause. In a 131-page document with a table of contents, the longest freeze went from about 460 ms to about 50 ms.
- Autosave no longer rereads preferences from disk or rechecks ODT documents every second while nothing changes.

Documents that name Aptos are drawn in Inter when Aptos is not installed and can take more pages. ODT forms with option buttons cannot be saved as DOCX. The application is about 20 MB larger. Engine issues #1, #99, #152 and #277 remain open, and #281 improves only in part.

Undo and Redo still refresh fields synchronously. Speed measurements used synthetic documents in a virtual machine with software rendering, before the engine update; gains on real hardware will differ.

## Leaf 0.1.0-alpha.46 — WordCraft 0.22 y escritura más fluida en documentos largos

- El motor WordCraft pasa de 0.17.0 a 0.22.0, con mejor fidelidad en ODT y DOCX, paginación de tablas y guardado en carpetas de red. Leaf mantiene su propia conservación de ODT y las comillas tal como se escriben en Reemplazar.
- Los documentos nuevos usan la fuente Inter, incluida en la aplicación. Al pegar palabras justo después de un punto se añade un espacio, y Copiar formato solo copia el formato de párrafo desde un cursor, un párrafo completo o varios.
- Los paneles Revisión, Esquema y las miniaturas se actualizan al hacer una pausa al escribir, no tras cada tecla. Con Revisión abierto en un documento largo, el trabajo entre pulsaciones baja a una séptima parte.
- Los campos, las referencias cruzadas y el índice se recalculan en segundo plano tras una pausa al escribir. En un documento de 131 páginas con índice, el bloqueo más largo baja de unos 460 ms a unos 50 ms.
- El autoguardado ya no vuelve a leer las preferencias ni a comprobar los documentos ODT cada segundo cuando no hay cambios.

Los documentos que piden Aptos se muestran en Inter si Aptos no está instalada y pueden ocupar más páginas. Los formularios ODT con botones de opción no se pueden guardar como DOCX. La aplicación ocupa unos 20 MB más. Los issues del motor #1, #99, #152 y #277 siguen abiertos, y #281 mejora solo en parte.

Deshacer y Rehacer siguen actualizando los campos de forma síncrona. Las mediciones de velocidad usaron documentos sintéticos en una máquina virtual con renderizado por software, antes de actualizar el motor; la mejora en equipos reales será distinta.
