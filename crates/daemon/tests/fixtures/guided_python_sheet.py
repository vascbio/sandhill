"""A workbook with a readme and a second worksheet holding conditions."""
from pathlib import Path
import sys
from zipfile import ZipFile


root = Path(sys.argv[1])
main = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
office = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
relations = 'http://schemas.openxmlformats.org/package/2006/relationships'
with ZipFile(root / 'conditions.xlsx', 'w') as workbook:
    workbook.writestr('_rels/.rels', f'''
        <Relationships xmlns="{relations}">
          <Relationship Id="rId1" Type="{office}/officeDocument" Target="xl/workbook.xml"/>
        </Relationships>'''.strip())
    workbook.writestr('[Content_Types].xml', '''
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
          <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
          <Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
        </Types>'''.strip())
    workbook.writestr('xl/workbook.xml', f'''
        <workbook xmlns="{main}" xmlns:r="{office}"><sheets>
          <sheet name="Readme" sheetId="1" r:id="rId1"/>
          <sheet name="Conditions" sheetId="2" r:id="rId2"/>
        </sheets></workbook>'''.strip())
    workbook.writestr('xl/_rels/workbook.xml.rels', f'''
        <Relationships xmlns="{relations}">
          <Relationship Id="rId1" Type="{office}/worksheet" Target="worksheets/sheet1.xml"/>
          <Relationship Id="rId2" Type="{office}/worksheet" Target="worksheets/sheet2.xml"/>
        </Relationships>'''.strip())
    for index, rows in enumerate([(('Read me',),), (('sample', 'condition'), ('folder_sample', 'control'), ('h5_sample', 'stimulated'))], 1):
        xml = []
        for number, row in enumerate(rows, 1):
            cells = ''.join(f'<c r="{column}{number}" t="inlineStr"><is><t>{text}</t></is></c>'
                            for column, text in zip('AB', row))
            xml.append(f'<row r="{number}">{cells}</row>')
        workbook.writestr(f'xl/worksheets/sheet{index}.xml',
                          f'<worksheet xmlns="{main}"><sheetData>{"".join(xml)}</sheetData></worksheet>')
