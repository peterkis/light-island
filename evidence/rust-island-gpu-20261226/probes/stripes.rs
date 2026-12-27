// Only for the isolated diagnostic copy. Shape from the test pattern, never from the UI.
pub(crate) fn calibration(base: &std::path::Path, name: &str)->Result<(),Box<dyn std::error::Error>> {
    use std::{fs,path::Path};
    use serde_json::{Value,json};
    fn load(path:&Path) -> Result<Pixmap,Box<dyn std::error::Error>> {
        let mut reader=png::Decoder::new(fs::File::open(path)?).read_info()?;
        let mut data=vec![0;reader.output_buffer_size()];
        let f=reader.next_frame(&mut data)?;
        let mut p=Pixmap::new(f.width,f.height).unwrap();
        let channels=match f.color_type{png::ColorType::Rgba=>4,png::ColorType::Rgb=>3,_=>panic!("bad image")};
        for (out,rgba) in p.data_mut().chunks_exact_mut(4).zip(data.chunks_exact(channels)){
            out[..3].copy_from_slice(&rgba[..3]);out[3]=255;
            if channels==4{assert_eq!(rgba[3],255)}
        }
        Ok(p)
    }
    let inputs:Value=serde_json::from_slice(&fs::read(base.join("cases.json"))?)?;
    let pattern=load(&base.join("pattern.png"))?;
    let (w,h)=(pattern.width()as usize,pattern.height()as usize);
    let mut summary=Vec::new();
    for frame in inputs["frames"].as_array().unwrap(){
        let reference=load(&base.join(frame["file"].as_str().unwrap()))?;
        let a=frame["a"].as_f64().unwrap();
        let rounded=(a*255.).round()/255.;
        for item in inputs["cases"].as_array().unwrap(){
            let sigma=item["sigma"].as_f64().unwrap();
            let x=item["x"].as_u64().unwrap() as usize;
            let y=item["y"].as_u64().unwrap() as usize;
            let margin=(3.*sigma).ceil().min(30.) as usize + 1;
            for opacity in [rounded,a]{
                let mut image=pattern.clone();
                let fade=if blur_and_fade(&mut image,sigma,(w as f64*0.5,h as f64*0.5),opacity){
                    1.
                } else {
                    gaussian(&mut image,sigma);opacity
                };
                let mut errors=[0_usize;3];
                let mut peaks=[0_u8;3];
                let mut counts=[0_usize;3];
                let mut sum=[0_i64;3];
                for j in margin..h-margin {
                    for i in margin..w-margin {
                        for k in 0..3{
                            let ours=quantize_channel(image.data()[(j*w+i)*4+k]as f64*fade);
                            let orig=reference.data()[((j+y)*reference.width()as usize+x+i)*4+k];
                            let e=ours.abs_diff(orig);
                            errors[k]+=e as usize;
                            peaks[k]=peaks[k].max(e);
                            counts[k]+=usize::from(e>0);
                            sum[k]+=i64::from(ours)-i64::from(orig);
                        }
                    }
                }
                summary.push(json!({"id":frame["file"],"sigma":sigma,"opacity":opacity,"rounded":rounded==opacity,"area":(w-margin*2)*(h-margin*2),"err":errors,"peak":peaks,"diff":counts,"bias":sum}));
                if a==rounded{break}
            }
        }
    }
    let file=fs::File::create_new(base.join(format!("{name}.json")))?;
    serde_json::to_writer_pretty(file,&summary)?;
    Ok(())
}
