"""Builds the fictional test documents used by the integration tests.

Every name, number and address here is invented. Run from this folder:
    python3 make_fixtures.py
Needs: reportlab, python-docx, Pillow.
"""
from reportlab.lib.pagesizes import A4
from reportlab.pdfgen import canvas
from PIL import Image, ImageDraw, ImageFont
import docx

TEXT = [
    "RENTAL AGREEMENT",
    "This agreement is made between Mario Rossi and Giulia Bianchi.",
    "Tenant e-mail: mario.rossi@example.com, phone +33 6 12 34 56 78.",
    "Rent is paid to IBAN IT60 X054 2811 1010 0000 0123 456.",
    "Codice fiscale of the tenant: RSSMRA85T10A562S.",
    "The flat is rented to MARIO ROSSI for twelve months.",
    "Mr Rossini, the agent, is not a party to this agreement.",
]

# 1. Born-digital PDF with metadata, a comment, a bookmark and a form field.
c = canvas.Canvas("contract.pdf", pagesize=A4)
c.setAuthor("Mario Rossi")
c.setTitle("Contract Mario Rossi")
c.setSubject("Rental for Mario Rossi")
y = 800
for line in TEXT:
    c.drawString(60, y, line)
    y -= 22
c.bookmarkPage("p1")
c.addOutlineEntry("Contract of Mario Rossi", "p1", level=0)
c.drawString(60, y - 20, "Signature:")
c.acroForm.textfield(name="signature", value="Mario Rossi", x=140, y=y - 30, width=200, height=20)
c.textAnnotation("Call Mario Rossi before signing", Rect=(400, 700, 450, 750))
c.showPage()
c.drawString(60, 800, "Page two mentions Giulia Bianchi and mario.rossi@example.com again.")
c.save()

# 2. Word document.
d = docx.Document()
d.add_heading("Job offer", level=1)
d.add_paragraph("Dear Mario Rossi, we are pleased to offer you the position.")
d.add_paragraph("Please reply to hr@example.org or call +39 333 1234567.")
d.save("letter.docx")

# 3. Photo / scan as an image, and the same scan inside a PDF.
font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 42)
img = Image.new("RGB", (2480, 1200), "white")
draw = ImageDraw.Draw(img)
draw.text((150, 150), "Patient: Mario Rossi", fill="black", font=font)
draw.text((150, 260), "Email: mario.rossi@example.com", fill="black", font=font)
draw.text((150, 370), "Phone: +33 6 12 34 56 78", fill="black", font=font)
img.save("scan.png")
img.rotate(90, expand=True).save("scan-sideways.png")  # turned 90 degrees counter-clockwise

c = canvas.Canvas("scan.pdf", pagesize=A4)
w, h = A4
c.drawImage("scan.png", 0, h - h * 1200 / 2480, width=w, height=h * 1200 / 2480)
c.save()

# 4. A large phone-style photo (JPEG, no resolution info) of the same page.
img.resize((4000, 1935)).save("photo.jpg", quality=85)
