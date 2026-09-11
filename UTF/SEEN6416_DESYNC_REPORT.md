# SEEN6416 — รายงานคำแปลเลื่อนช่อง (line desync)

เทียบ `UTF/SEEN6416_THAI_BUG.utf` กับ `UTF-Original/SEEN6416.utf`

พบ **133 บรรทัด** ที่แท็กผู้พูดไม่ตรงกับสคริปต์ต้นฉบับ กระจุกอยู่ในช่วง `<0125>`–`<0319>`
คำแปลไทยในช่วงนี้เป็นเนื้อหาของ **ฉากอีกเวอร์ชันหนึ่ง** จึงไปตกอยู่ผิดช่อง
ต้องแปลใหม่ให้ตรงช่องต่อช่อง (1 ต่อ 1) กับคอลัมน์ EN ด้านล่าง

| # | EN (ต้นฉบับ Steam) | TH (ปัจจุบัน — ผิดช่อง) |
|---|---|---|
| 0125 | `She says, after I grab the back of her collar.` | `\{古河}เอ่อ คือว่า...` |
| 0126 | `\{\m{B}}Hold on, why are we splitting up here first?` | `เธอชี้มือกลับไปทางโรงเรียน` |
| 0129 | `\{古河}It's fine. You're wearing our school uniform.` | `ยัยนี่...` |
| 0131 | `\{\m{B}}Hell, it'd be even weirder if your parents let a stranger right into their house and we all started wa` | `\{古河}มะ ไม่เป็นไรค่ะ! หนูไปคนเดียวได้ค่ะ!` |
| 0132 | `\{古河}Like I said, I'm confident it'll all be okay, trust me.` | `เธอละล่ำละลักปฏิเสธอย่างเกรงใจ` |
| 0135 | `What kind of family are they? I can't even imagine...` | `\{\m{B}}งั้นก็ระวังตัวด้วยล่ะ` |
| 0136 | `I look up to the sky.` | `\{古河}ค่ะ!` |
| 0137 | `\{\m{B}}Oh no.` | `เธอก้มศีรษะให้ผมอย่างสุภาพ ก่อนจะหมุนตัววิ่งเหยาะๆ ย้อนกลับขึ้นเนินไปทางโรงเรียน` |
| 0139 | `\{古河}You'll have no trouble finding it if you just go to the park!` | `แล้วผมก็เริ่มออกเดินมุ่งหน้าไปยังสวนสาธารณะ` |
| 0142 | `\{\m{B}}(She really is ignorant about how society works, isn't she...)` | `ภายนอกดูเป็นร้านเบเกอรี่ขนาดกะทัดรัด บรรยากาศเงียบสงบและดูอบอุ่นเป็นกันเอง` |
| 0146 | `\{\m{B}}...` | `บนกระจกหน้าร้านมีป้ายโปสเตอร์รูปขนมปังน่าทานติดอยู่หลายแผ่น` |
| 0149 | `\{\m{B}}(She'd probably go look for me...)` | `เสียงกระดิ่งหน้าร้านดังกังวานใส` |
| 0151 | `\{\m{B}}*Sigh*` | `\{早苗}ยินดีต้อนรับค่า` |
| 0155 | `\{\m{B}}(Agh, dammit.)` | `\{早苗}เชิญเลือกดูขนมปังตามสบายเลยนะคะ เพิ่งอบเสร็จใหม่ๆ ร้อนๆ เลยค่ะ` |
| 0156 | `I shake my head to snap out of it.` | `\{\m{B}}เอ่อ... ขอบคุณครับ` |
| 0162 | `All that'll happen is I'll eat dinner at her house, then head home. Nothing more, nothing less.` | `\{\m{B}}(นะ นี่มันขนมปังประเภทไหนกันวะเนี่ย...?)` |
| 0163 | `\{\m{B}}(That's what I'll do...)` | `\{早苗}แหม สนใจขนมปังสูตรพิเศษที่ฉันเพิ่งคิดค้นขึ้นมาเหรอคะ?` |
| 0165 | `\{\m{B}}So this is the place, huh?` | `\{早苗}ชิ้นนั้นคือ \"ขนมปังไส้ต้มจับฉ่ายสมุนไพร\" ค่ะ! เป็นผลงานชิ้นเอกที่ผสมผสานระหว่างอาหารเพื่อสุขภาพกับขนมปั` |
| 0166 | `I see a bakery immediately across the street from the park.` | `\{\m{B}}เอ่อ... ต้มจับฉ่ายในขนมปังเหรอครับ...?` |
| 0167 | `The billboard says "Furukawa Bread."` | `\{早苗}ค่ะ! ลองชิมดูสักหน่อยมั้ยคะ? ฉันตัดแบ่งเป็นชิ้นเล็กๆ ไว้ให้ชิมด้วยนะคะ` |
| 0168 | `\{\m{B}}(What a plain-looking store...)` | `เธอยื่นจานชิมที่มีขนมปังหน้าตาพิศดารชิ้นเล็กๆ เสียบไม้จิ้มฟันมาตรงหน้าผม` |
| 0170 | `They seem to still be open.` | `\{\m{B}}(อึก... ปฏิเสธไม่ได้ซะด้วยสิ...)` |
| 0174 | `I step through the door and enter inside.` | `\{\m{B}}(คะ โคตรไม่อร่อยเลยโว้ยยยย!!)` |
| 0175 | `\{\m{B}}...` | `\{早苗}เป็นยังไงบ้างคะ? อร่อยมั้ยคะ?` |
| 0177 | `\{\m{B}}Heyo!` | `ถ้าผมตอบความจริงออกไปตรงๆ เธอคงต้องช็อกแน่ๆ...` |
| 0180 | `But don't get anything in reply.` | `\{早苗}เอ๊ะ? ไม่เหมือนใคร... แปลว่ามันแปลกเหรอคะ?` |
| 0182 | `\{\m{B}}(In that case, someone could help themselves to as much food as they wanted...)` | `\{早苗}แปลว่า... ขนมปังของฉัน... ไม่อร่อยเหรอคะ...?` |
| 0184 | `\{\m{B}}(There's a lot left. What're they gonna do with all this...?)` | `\{早苗}ฮึก... ขนมปังของฉัน... มันไม่อร่อยสินะคะ... ฮืออออ!` |
| 0185 | `Though it's already quite late, the trays are covered in bread.` | `\{早苗}ฮือออออออออ!` |
| 0190 | `\{\m{B}}(There's something in this...)` | `*ปัง!*` |
| 0191 | `\{声}Good evening.` | `ชายวัยกลางคนร่างสูงใหญ่ ผิวคล้ำ ในปากคาบบุหรี่ พลางถือขนมปังชิ้นโตวิ่งพรวดพราดออกมาจากหลังร้าน!` |
| 0192 | `Suddenly, I hear a voice come from behind.` | `\{秋生}ซานาเอะะะะะะะะะะะะะะะะะะะะะะ!!` |
| 0194 | `Judging by the apron she's wearing, she probably works here.` | `\{秋生}ขนมปังของเธอน่ะ... ขนมปังของเธอน่ะ!!` |
| 0196 | `\{Furukawa & Mother}That's this week's new product. Try it out, please!` | `\{秋生}ฉันรักมันที่สุดในโลกเลยโว้ยยยยยยยยยยยยยยยยยยยยยยยยยยยยยยย!!` |
| 0197 | `\{\m{B}}How much is it?` | `แล้วเขาก็กระโจนพรวดพุ่งตัวทะลุประตูร้านวิ่งไล่ตามเธอไปตามถนนอย่างสุดชีวิต!` |
| 0198 | `\{Furukawa & Mother}You don't need to pay anything. It'll just go to waste otherwise.` | `\{\m{B}}...` |
| 0199 | `\{\m{B}}Lucky for me!` | `...` |
| 0200 | `\{Furukawa & Mother}The concept behind that piece is "calm."` | `นี่มันเกิดเรื่องบ้าอะไรขึ้นวะเนี่ย...` |
| 0201 | `\{\m{B}}Huh? So I'll feel calm if I eat this?` | `ผมยืนเคว้งคว้างอยู่กลางร้านขนมปังอันเงียบสงบเพียงลำพัง` |
| 0202 | `\{Furukawa & Mother}Yes. I think you'll feel quite calm.` | `สายลมยามเย็นพัดผ่านประตูกระจกที่เปิดอ้าซ่าเข้ามาเบาๆ` |
| 0203 | `\{\m{B}}...` | `เวลาผ่านไปครู่หนึ่ง...` |
| 0207 | `\{Furukawa & Mother}It's full of rice crackers. Isn't it amazing? I think it's a winning idea.` | `\{古河}แฮ่ก... แฮ่ก... ขอโทษที่ให้รอนะคะ คุณ` |
| 0209 | `\{Furukawa & Mother}It's called... ` | `เธอกวาดสายตามองไปรอบๆ ร้านอันว่างเปล่า` |
| 0210 | `rice cracker bread!` | `\{古河}เอ๊ะ? คุณพ่อกับคุณแม่ไม่อยู่เหรอคะ?` |
| 0211 | `Exactly as advertised, I see.` | `\{\m{B}}เอ่อ... วิ่งเตลิดออกไปข้างนอกเมื่อกี้แล้วน่ะ` |
| 0212 | `\{Furukawa & Mother}I think that everyone from children to the elderly will love eating these.` | `\{古河}อ๊ะ... อย่าบอกนะคะว่า...` |
| 0213 | `I'd expect a broad outpouring of disgust for them, to be frank.` | `\{\m{B}}อืม... มุกชิมขนมปังน่ะ` |
| 0214 | `\{Furukawa & Mother}...` | `\{古河}ฮะๆ... อีกแล้วเหรอคะเนี่ย...` |
| 0216 | `\{Furukawa & Mother}Um... do you not like it?` | `\{古河}เดี๋ยวสักพักพวกท่านก็คงวิ่งกลับมากันเองแหละค่ะ เชิญเข้ามาข้างในก่อนสิคะ` |
| 0218 | `\{\m{B}}Yeah... I'm gonna give this to you straight: no one would ever buy this.` | `ด้านในเป็นห้องนั่งเล่นสไตล์ญี่ปุ่นที่ปูด้วยเสื่อทาทามิ บรรยากาศดูอบอุ่นและเป็นกันเอง` |
| 0219 | `\{Furukawa & Mother}Wh...what could be the problem...? Is it the name?` | `ตรงกลางห้องมีโต๊ะอาหารเตี้ยตั้งอยู่` |
| 0220 | `\{Furukawa & Mother}I'm not very confident about the name, you know.` | `\{古河}เชิญนั่งตามสบายเลยนะคะ เดี๋ยวหนูไปเตรียมชงน้ำชามาให้นะคะ` |
| 0221 | `\{Furukawa & Mother}Oh, what should I change it to...` | `\{\m{B}}อืม ขอบคุณนะ` |
| 0222 | `\{Furukawa & Mother}It's all crumbly, so... maybe, just, "crumbly bread"...?` | `ผมนั่งลงบนเบาะรองนั่งตรงโต๊ะอาหาร` |
| 0223 | `\{Furukawa & Mother}Or would "crackly bread" be better?` | `ไม่นานนัก ประตูหน้าร้านก็เปิดออกพร้อมกับเสียงหัวเราะอย่างร่าเริง` |
| 0224 | `\{\m{B}}Uh, may I?` | `\{秋生}ฮ่าๆๆๆ! เห็นมั้ยล่ะซานาเอะ! ฉันบอกแล้วว่าขนมปังของเธอมันยอดเยี่ยมที่สุดในปฐพี!` |
| 0225 | `\{Furukawa & Mother}Please, go ahead.` | `\{早苗}แหม อากิโอะล่ะก็... พูดจาเกินไปแล้วนะคะ แต่ก็ขอบคุณนะคะที่ช่วยพูดให้ฉันสบายใจน่ะ` |
| 0226 | `\{\m{B}}I think the problem is more fundamental than that.` | `ทั้งสองคนเดินควงแขนกันกลับเข้ามาในบ้านอย่างชื่นมื่น ราวกับเหตุการณ์ดราม่าเมื่อครู่นี้ไม่เคยเกิดขึ้นมาก่อน` |
| 0227 | `\{Furukawa & Mother}Oh?` | `\{秋生}โอ๊ะ?` |
| 0228 | `\{\m{B}}Where you went wrong was having the idea of putting rice crackers in bread in the first place.` | `ชายวัยกลางคนชะงักฝีเท้าเมื่อหันมาสบตากับผมที่กำลังนั่งอยู่ตรงโต๊ะอาหาร` |
| 0229 | `\{Furukawa & Mother}But... isn't it tasty?` | `เขาหรี่ตามองผมอย่างพิจารณาตั้งแต่หัวจรดเท้า` |
| 0230 | `\{\m{B}}I'm saying this because it isn't.` | `\{秋生}แกเป็นใครวะ? เจ้าหนู` |
| 0231 | `\{Furukawa & Mother}...` | `\{\m{B}}เอ่อ... ผมชื่อ` |
| 0233 | `*Dash*` | `\{古河}คุณพ่อคะ! เขาเป็นเพื่อนร่วมชั้นที่โรงเรียนของหนูเองค่ะ วันนี้หนูเป็นคนชวนเขามาทานมื้อเย็นที่บ้านเราเองค่ะ` |
| 0235 | `\{\m{B}}Hey, what's wrong with you? Are you a child or something?!` | `\{秋生}เพื่อนงั้นเรอะ...?` |
| 0237 | `The store is empty once again.` | `\{秋生}เหอะ... นึกว่าใคร ที่แท้ก็เจ้าเด็กเกเรที่ชอบทำตัวไร้สาระไปวันๆ นี่เอง` |
| 0238 | `I just stand there, dumbfounded and alone.` | `\{\m{B}}...` |
| 0239 | `\{\m{B}}(Guess the apple doesn't fall too far from the tree...)` | `รู้ได้ยังไงวะเนี่ย?` |
| 0240 | `I can't help but think of the saying.` | `\{秋生}หน้าตาแกมันฟ้องโว้ย! สายตาแบบคนเบื่อโลก แถมยังแผ่ออร่าความขี้เกียจออกมาเต็มพิกัดขนาดนี้ มีแต่พวกเด็กมีปัญ` |
| 0241 | `What kind of family environment is this exactly, anyway?` | `\{\m{B}}ลุงเองก็ดูไม่เหมือนคนปกติธรรมดาสักเท่าไหร่หรอกนะ` |
| 0242 | `...I gradually start to feel more and more uneasy.` | `\{秋生}ว่าไงนะไอ้หนุ่ม?! กล้าดียังไงมาเรียกข้าว่าลุงฟะ! ข้าเพิ่งจะอายุสามสิบกว่าๆ เองนะโว้ย!` |
| 0243 | `I hope that her dad is normal at least.` | `\{早苗}อากิโอะคะ อย่าไปหาเรื่องแขกสิคะ เสียมารยาทนะคะ` |
| 0244 | `\{声}Hey, you! What're you gonna do about this?!` | `หญิงสาวที่ตามเข้ามาดุเขาเบาๆ ก่อนจะหันมายิ้มหวานให้ผม` |
| 0245 | `I hear a menacing voice call out from behind me.` | `\{早苗}ยินดีต้อนรับสู่บ้านฟุรุคาวะนะคะ ฉันชื่อ ซานาเอะ เป็นแม่ของนางิสะค่ะ` |
| 0246 | `I turn to face it. This time, I see a man with a threatening expression staring at me.` | `\{\m{B}}เอ่อ สวัสดีครับ... ผมโอคาซากิครับ` |
| 0247 | `Don't tell me... is this her dad?` | `\{早苗}เมื่อกี้ต้องขอโทษด้วยนะคะที่ทำให้ตกใจน่ะค่ะ` |
| 0248 | `He's young, just like her mom. He seems like a teenage delinquent that aged, but never managed to grow up.` | `\{\m{B}}มะ ไม่เป็นไรครับ...` |
| 0249 | `\{古河・父}What you need to do is just eat it and tell her it's delicious.` | `\{秋生}ชิ! เอาเถอะ ในเมื่อยัยหนูของข้าเป็นคนชวนแกมา วันนี้ข้าจะยอมให้แกนั่งร่วมโต๊ะด้วยสักมื้อละกัน!` |
| 0250 | `\{古河・父}It's called being decent. It's called having manners!` | `\{秋生}แต่จำไว้นะเว้ย ถ้าแกคิดจะทำเรื่องมิดีมิร้ายกับลูกสาวข้าล่ะก็ ข้าจะเอาไม้เบสบอลฟาดกบาลแกให้แยกเป็นเสี่ยงๆ ` |
| 0251 | `That's not something I do for someone I'm meeting for the first time.` | `\{古河}คุณพ่อคะ! พูดจาแบบนั้นมันน่าเกลียดนะคะ!` |
| 0252 | `\{古河・父}The truth is always harsh, you see.` | `\{秋生}ฮึ่ม! คนเป็นพ่อก็ต้องคอยปกป้องลูกสาวสิวะ!` |
| 0253 | `\{古河・父}How cold-hearted could you be to just come right out and give her the truth?!` | `\{\m{B}}(พ่อลูกคู่นี้เสียงดังพอกันเลยแฮะ...)` |
| 0254 | `\{古河・父}Just imagine if your parents suddenly told you one day that they actually picked you up as a baby from ` | `\{早苗}เอาล่ะค่ะทุกคน เลิกทะเลาะกันได้แล้วนะคะ เดี๋ยวฉันกับนางิสะจะไปช่วยกันทำกับข้าวเย็นแล้วล่ะค่ะ` |
| 0255 | `\{古河・父}You'd feel a little blue, wouldn't ya?` | `\{古河}ค่ะคุณแม่ เดี๋ยวหนูช่วยนะคะ` |
| 0256 | `\{古河・父}That's why you should tell her that bread tastes good.` | `สองแม่ลูกเดินหายเข้าไปในครัว ทิ้งให้ผมต้องนั่งประจันหน้ากับคุณพ่อขี้โวยวายตามลำพัง` |
| 0257 | `\{古河・父}Well?! What do ya have to say?!` | `อากิโอะหยิบบุหรี่ขึ้นมาจุดสูบ พลางพ่นควันสีเทาจางๆ ออกมาทางหน้าต่าง` |
| 0258 | `\{\m{B}}...` | `\{秋生}เฮ้ย เจ้าหนู` |
| 0259 | `\{古河・父}I'm not gonna let you act like this isn't your problem just because you're a customer.` | `\{\m{B}}ครับ?` |
| 0260 | `\{古河・父}Everyone around here eats her bread and tells her it's delightful, like if clouds and rainbows had flav` | `\{秋生}แกสนิทกับยัยหนูนางิสะมากแค่ไหนวะ?` |
| 0261 | `\{古河・父}It's an unspoken rule. A code. A law!` | `\{\m{B}}ก็เพิ่งรู้จักกันเมื่อวานนี้เองครับ` |
| 0262 | `This is absurd.` | `\{秋生}เมื่อวานนี้เรอะ...?` |
| 0263 | `\{古河・父}Don't break it.` | `เขาหรี่ตามองผมอีกครั้ง คราวนี้แววตาดูจริงจังและสุขุมขึ้นผิดกับเมื่อกี้ลิบลับ` |
| 0264 | `\{古河・父}'Cause if you do, I'mma stomp a mudhole in ya, then walk it dry!` | `\{秋生}ยัยหนูน่ะ ร่างกายอ่อนแอมาตั้งแต่เด็กแล้ว แถมปีที่แล้วยังต้องหยุดเรียนไปทั้งปีเพราะป่วยหนักอีก` |
| 0265 | `What kind of ridiculous home have I walked into?` | `\{秋生}พอต้องกลับมาเรียนซ้ำชั้น เพื่อนฝูงในรุ่นเดียวกันก็จบการศึกษากันไปหมด ทำให้ยัยหนูไม่กล้าคุยกับใครในห้องใหม` |
| 0266 | `\{古河・父}Agh, that's a lot of leftover bread again.` | `\{\m{B}}...` |
| 0267 | `The man grumbles as he walks around the store.` | `\{秋生}ตั้งแต่เปิดเทอมมา ยัยหนูมักจะกลับบ้านมาด้วยสีหน้าเศร้าๆ ตลอดเวลา...` |
| 0268 | `He starts grabbing bread off trays and stuffing them into plastic bags in front of me.` | `\{秋生}แต่วันนี้ ตอนที่ยัยหนูวิ่งกลับมาที่บ้านเพื่อชวนแกมากินข้าว หน้าตาของยัยหนูดูมีความสุขและสดใสมากเลยว่ะ` |
| 0269 | `\{古河・父}What the...` | `\{\m{B}}...` |
| 0270 | `\{古河・父}We've only sold one of Sanae's cracker breads!` | `\{秋生}เพราะงั้น... ข้าก็เลยต้องขอบใจแกด้วยล่ะนะ ที่ยอมเป็นเพื่อนคุยกับยัยหนูน่ะ` |
| 0271 | `And it's in my hands.` | `\{\m{B}}ผมก็ไม่ได้ทำอะไรมากมายขนาดนั้นหรอกครับ แค่บังเอิญเจอกันเฉยๆ` |
| 0272 | `\{古河・父}...These guys are going to Isogai-san's house, then.` | `\{秋生}ฮ่าๆๆ! ปากแข็งไม่เบานี่หว่าไอ้หนุ่ม!` |
| 0274 | `\{古河・父}Aagh, this one hasn't sold at all either!` | `\{秋生}ชอบทำตัวเย็นชาปากไม่ตรงกับใจแบบนี้แหละ ถูกใจข้าชะมัด!` |
| 0276 | `I quietly do an about-face and attempt to exit the store.` | `\{早苗}อาหารเย็นเสร็จเรียบร้อยแล้วค่า!` |
| 0277 | `\{古河・父}Hey, you! I recognize that uniform. Don't you go to the same school as my kid?` | `เสียงหวานๆ ของซานาเอะดังขึ้นพร้อมกับกลิ่นหอมของอาหารที่ลอยฟุ้งออกมาจากในครัว` |
| 0279 | `\{古河・父}Hey, I said hold on.` | `มีทั้งซุปมิโซะร้อนๆ ปลาทอดกรอบ สลัดผักสด และกับข้าวหน้าตาน่าทานอีกหลายอย่าง` |
| 0280 | `\{\m{B}}That's right, I do. So what?` | `\{秋生}โอ้โห! วันนี้น่ากินเป็นบ้าเลยว่ะ!` |
| 0281 | `\{古河・父}Are you Nagisa's friend?` | `\{古河}เชิญทานให้อร่อยนะคะ คุณ` |
| 0282 | `\{\m{B}}Yeah, you got a problem with that?` | `` |
| 0283 | `\{古河・父}Ugh... you should've said that earlier.` | `\{\m{B}}ขอบคุณครับ น่ากินมากเลยครับ` |
| 0284 | `\{古河・父}Hey, Sanae! We're going all-out tonight!` | `\{Furukawa & Mother}จะทานแล้วนะคะ / จะทานแล้วนะค้า~` |
| 0285 | `He approaches me and grabs both of my shoulders.` | `\{秋生}จะกินแล้วโว้ยยยย!` |
| 0289 | `There's no way I can resist.` | `\{\m{B}}อร่อยมากเลยครับ!` |
| 0290 | `The table is absolutely covered with rows of leftover bread.` | `\{早苗}แหม ดีใจจังเลยค่ะที่ชอบ ทานเยอะๆ เลยนะคะ` |
| 0291 | `\{早苗}I'm sorry. I didn't know you were Nagisa's friend.` | `\{古河}หนูดีใจจังเลยค่ะที่คุณ` |
| 0292 | `\{早苗}Heh heh... I feel embarrassed now. If I'd known, I wouldn't have acted like that in front of you...` | ` ชอบน่ะค่ะ` |
| 0293 | `I guess that's a frequent sight to her customers.` | `\{秋生}เฮ้ยๆ อย่ามัวแต่กินกับข้าวนะเว้ย! ลองนี่ด้วยสิ!` |
| 0294 | `\{古河・父}Hah! Don't worry about it, Sanae. He's a little bit of a weirdo.` | `อากิโอะคีบกับข้าวอีกจานส่งมาวางในถ้วยของผม` |
| 0295 | `\{早苗}You shouldn't say things like that to a customer.` | `บรรยากาศบนโต๊ะอาหารเต็มไปด้วยเสียงหัวเราะและการพูดคุยหยอกล้อกันอย่างสนุกสนาน` |
| 0297 | `\{古河・父}In any case, this is something to celebrate. I can't believe Nagisa was able to bring a friend to the h` | `นี่สินะ... สิ่งที่เรียกว่า \"มื้อค่ำของครอบครัว\"` |
| 0298 | `\{早苗}Not only that, but a boy, Akio-san!` | `ภาพความทรงจำที่เลือนรางในวัยเด็กของผมผุดขึ้นมาในห้วงความคิด` |
| 0299 | `\{秋生}What?! A man?!?!` | `โต๊ะอาหารที่บ้านของผมมักจะเงียบเหงา เย็นเยียบ และว่างเปล่าอยู่เสมอ...` |
| 0301 | `\{早苗}Maybe he's even her boyfriend.` | `\{古河}คุณ` |
| 0302 | `\{秋生}Pfft! Like I'd hand Nagisa over to a wuss like him! Get lost, scram!` | ` เป็นอะไรไปเหรอคะ? นิ่งไปเลย...` |
| 0305 | `\{秋生}But even if you tried... Even. If. You tried... I still wouldn't hand her over!` | `\{早苗}แหม อากิโอะนี่ล่ะก็ ปากหวานจังเลยนะคะ~` |
| 0306 | `\{\m{B}}Uh, which is it, because you basically just contradicted yourself there.` | `\{秋生}หวานกับเธอคนเดียวแหละน่าที่รัก!` |
| 0307 | `\{早苗}Now, now... Just eat up, okay?` | `\{古河}ฮะๆ คุณพ่อกับคุณแม่นี่ล่ะก็ หวานกันไม่เกรงใจคุณ` |
| 0309 | `\{早苗}This one is popular. I think it's really delicious.` | `\{\m{B}}ไม่เป็นไรหรอก ดูเพลินดีออก` |
| 0311 | `..."An unspoken rule. \p` | `\{早苗}เอาล่ะค่ะ ถึงเวลาของหวานแล้วนะคะ!` |
| 0312 | `A code. \p` | `\{\m{B}}(ยะ อย่าบอกนะว่า...)` |
| 0315 | `\{声}I'm home!` | `\{\m{B}}(ฟู่... ค่อยยังชั่วแฮะ นึกว่าจะเอาขนมปังประหลาดออกมาซะอีก...)` |
| 0317 | `\{秋生}The princess has returned.` | `\{\m{B}}ครับ?` |
| 0318 | `It seems like Furukawa is finally back.` | `\{秋生}ชื่อจริงของแกน่ะ มันฟังดูธรรมดาไปหน่อยว่ะ` |
| 0319 | `I'm saved... \p` | `\{\m{B}}หา? ชื่อผมเนี่ยนะธรรมดา?` |