## Leaf 0.1.0-alpha.46 — WordCraft 0.22, table and image tools, and safer saving

- The WordCraft engine moves from 0.17.0 to 0.22.0, with better ODT and DOCX fidelity, table pagination and saving to network folders. Text now follows columns of different widths, footnotes stay on their page, and two consecutive tables can be joined.
- Typing in long documents is smoother: panels, fields and the table of contents refresh when you pause. In a 131-page document with a table of contents, the longest freeze went from about 460 ms to about 50 ms.
- Tables gain borders for the selected cells or the whole table, cell margins, an accessible description and commands to clear or delete cells. Images gain editable transparency and borders, separate wrapping and position, and a choice of size when replaced. Screen readers read an image's alternative text in the document.
- Numbering designs change without restarting the list, and a custom list design can be applied again. Paragraph shading can have space above and below the text, Words Only works with every underline, and deleting a whole paragraph no longer changes the format of the next one.
- Shortcuts work with non-Latin keyboard layouts. Leaf warns before exporting an incomplete PDF, offers Save As when a file is read-only, no longer offers to recover documents closed normally in the cases found, and announces only fonts that are really missing. The application icon is redrawn.

New documents use the embedded Inter font. Documents that name Aptos are drawn in Inter when Aptos is not installed and can take more pages. ODT forms with option buttons cannot be saved as DOCX. ODT cannot keep image transparency, image borders or table descriptions: Leaf asks to save those documents as DOCX. Recovery copies left by earlier versions are still offered once.

Leaf now builds WordCraft from its own branch, with a few changes that are not in the official version. Undo and Redo still refresh fields synchronously. Speed was measured with synthetic documents in a virtual machine, before the engine update. The new features have not been tried in Microsoft Word.

## Leaf 0.1.0-alpha.46 — WordCraft 0.22, herramientas de tabla e imagen y guardado más seguro

- El motor WordCraft pasa de 0.17.0 a 0.22.0, con mejor fidelidad en ODT y DOCX, paginación de tablas y guardado en carpetas de red. El texto se adapta a columnas de distinta anchura, las notas al pie se mantienen en su página y se pueden unir dos tablas seguidas.
- Escribir en documentos largos es más fluido: los paneles, los campos y el índice se actualizan al hacer una pausa. En un documento de 131 páginas con índice, el bloqueo más largo baja de unos 460 ms a unos 50 ms.
- Las tablas ganan bordes para las celdas seleccionadas o toda la tabla, márgenes de celda, una descripción accesible y órdenes para vaciar o eliminar celdas. Las imágenes ganan transparencia y bordes editables, ajuste y posición por separado, y elección de tamaño al reemplazarlas. Los lectores de pantalla leen el texto alternativo de las imágenes en el documento.
- El diseño de numeración se puede cambiar sin reiniciar la lista, y un diseño de lista personalizado se puede volver a aplicar. El sombreado de párrafo admite espacio sobre y bajo el texto, Solo palabras funciona con todos los subrayados y eliminar un párrafo entero ya no cambia el formato del siguiente.
- Los atajos funcionan con teclados no latinos. Leaf avisa antes de exportar un PDF incompleto, ofrece Guardar como si el archivo es de solo lectura, ya no propone recuperar documentos cerrados con normalidad en los casos encontrados y anuncia solo las fuentes que faltan de verdad. El icono de la aplicación está redibujado.

Los documentos nuevos usan la fuente Inter, incluida en la aplicación. Los que piden Aptos se muestran en Inter si Aptos no está instalada y pueden ocupar más páginas. Los formularios ODT con botones de opción no se pueden guardar como DOCX. ODT no puede conservar la transparencia ni los bordes de imagen, ni las descripciones de tabla: Leaf pide guardar esos documentos como DOCX. Las copias de recuperación que dejaron versiones anteriores se siguen ofreciendo una vez.

Leaf compila ahora WordCraft desde su propia rama, con unos pocos cambios que no están en la versión oficial. Deshacer y Rehacer siguen actualizando los campos de forma síncrona. La velocidad se midió con documentos sintéticos en una máquina virtual, antes de actualizar el motor. Las funciones nuevas no se han probado en Microsoft Word.
