        let count=std::env::var("FIRST").unwrap_or_default().parse().unwrap_or(0);
        let end=std::env::var("END").unwrap_or_default().parse().unwrap_or(65535);
        let n=id[..4].parse::<usize>()?;
        if n>end {break}
        if n<count {continue}
        if std::env::var_os("SAVE").is_some(){let mut view=tiny_skia::Pixmap::new(env.width,env.height).unwrap();view.data_mut()[..bitmap.data().len()].copy_from_slice(bitmap.data());export(view,env.height,&output.join(format!("{id}.png")))?;}
        let path=timeline.parent().unwrap().join("reference").join(format!("{id}.png"));
        let mut decoder=png::Decoder::new(fs::File::open(path)?).read_info()?;
        let mut source=vec![0; decoder.output_buffer_size()];
        let info=decoder.next_frame(&mut source)?;
        assert_eq!(info.color_type,png::ColorType::Rgba);
        let mut count=0;let mut error=0;let mut largest=0;let mut alphas=0;
        let mut grid=vec![[0;2];(env.height as usize).div_ceil(10)];
        let px=bitmap.pixels();
        let mut point=Vec::new();
        let points=std::env::var("POINTS").unwrap_or_default().parse().unwrap_or(2);
        for (index,ref_pixel)in source.chunks_exact(4).enumerate(){
            if ref_pixel[3]==0&&px.get(index).is_none_or(|p|p.alpha()==0){continue;}
            let (r,g,b,a)=if let Some(pixel)=px.get(index){let [r,g,b,a]=straight([pixel.red(),pixel.green(),pixel.blue(),pixel.alpha()]);(r,g,b,a)} else {(0,0,0,0)};
            let current=[r,g,b,a];
            if current==ref_pixel {continue}
            count+=1;alphas+=i32::from(ref_pixel[3]!=a);
            let mut err=0;
            for (l,v) in current.iter().zip(ref_pixel){let e=l.abs_diff(*v) as i32;err+=e;largest=largest.max(e);}
            let row=index/env.width as usize;let col=index%env.width as usize;
            grid[row/10][0]+=1;grid[row/10][1]+=err;error+=err;
            if point.len()<points{point.push((col,row,current,ref_pixel));}
        }
        geometry.push(json!({"id":id,"changed":count,"error":error,"peak":largest,"alpha":alphas,"grid":grid,"p":point}));
